import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import Ajv2020 from "ajv/dist/2020.js";
import addFormats from "ajv-formats";
import { z } from "zod";
import { schemaRegistry } from "../src/generated/schemas";

interface SafeParser {
  safeParse(input: unknown): { success: boolean };
}

interface ApiResponse {
  status: number;
  contentType: string | null;
  value: unknown;
}

interface Exchange {
  id: string;
  schema: string;
  value: unknown;
}

interface ServerProcess {
  child: ChildProcess;
  baseUrl: string;
  logs: string[];
  closed: Array<Promise<void>>;
}

interface RustVerdict {
  id: string;
  schema: string;
  accept: boolean;
}

const here = dirname(fileURLToPath(import.meta.url));
const packageDir = resolve(here, "..");
const repoRoot = resolve(packageDir, "..", "..");
const schemaDir = join(repoRoot, "contracts", "schemas", "v1");

function requiredEnv(name: string): string {
  const value = process.env[name];
  if (value === undefined || value.length === 0) {
    throw new Error(`missing required environment variable ${name}`);
  }
  return value;
}

function runCargo(argumentsList: string[]): void {
  const result = spawnSync("cargo", argumentsList, {
    cwd: repoRoot,
    encoding: "utf8",
  });
  if (result.error !== undefined) {
    throw new Error(`failed to start cargo: ${result.error.message}`);
  }
  if (result.status !== 0) {
    throw new Error(
      `cargo ${argumentsList.join(" ")} failed with status ${String(result.status)}: ${result.stderr.slice(-2000)}`,
    );
  }
}

function cargoTargetDir(): string {
  const result = spawnSync(
    "cargo",
    ["metadata", "--no-deps", "--format-version", "1"],
    {
      cwd: repoRoot,
      encoding: "utf8",
    },
  );
  if (result.error !== undefined) {
    throw new Error(`failed to start cargo metadata: ${result.error.message}`);
  }
  if (result.status !== 0) {
    throw new Error(
      `cargo metadata failed with status ${String(result.status)}: ${result.stderr.slice(-2000)}`,
    );
  }
  const parsed: unknown = JSON.parse(result.stdout);
  if (
    typeof parsed !== "object" ||
    parsed === null ||
    Array.isArray(parsed)
  ) {
    throw new Error("cargo metadata returned a non-object payload");
  }
  const target = (parsed as Record<string, unknown>)["target_directory"];
  if (typeof target !== "string") {
    throw new Error("cargo metadata did not provide target_directory");
  }
  return target;
}

function objectValue(value: unknown, label: string): Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new Error(`${label} must be a JSON object`);
  }
  return value as Record<string, unknown>;
}

function stringField(
  record: Record<string, unknown>,
  key: string,
  label: string,
): string {
  const value = record[key];
  if (typeof value !== "string" || value.length === 0) {
    throw new Error(`${label}.${key} must be a non-empty string`);
  }
  return value;
}

function listeningAddress(line: string): string | undefined {
  if (!line.includes("jixia server listening")) {
    return undefined;
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(line) as unknown;
  } catch {
    return undefined;
  }
  const envelope = objectValue(parsed, "server log");
  const fields = objectValue(envelope["fields"], "server log fields");
  const address = fields["address"];
  return typeof address === "string" ? address : undefined;
}

async function startServer(env: NodeJS.ProcessEnv): Promise<ServerProcess> {
  const child = spawn(serverBin, [], {
    cwd: repoRoot,
    env,
    stdio: ["ignore", "pipe", "pipe"],
  });
  const stdout = child.stdout;
  const stderr = child.stderr;
  if (stdout === null || stderr === null) {
    child.kill();
    throw new Error("server pipes are unavailable");
  }
  const logs: string[] = [];
  const closed: Array<Promise<void>> = [];
  let resolveAddress: (address: string) => void = () => undefined;
  let rejectAddress: (error: Error) => void = () => undefined;
  let settled = false;
  const addressPromise = new Promise<string>((resolvePromise, rejectPromise) => {
    resolveAddress = resolvePromise;
    rejectAddress = rejectPromise;
  });
  const output = createInterface({ input: stdout });
  const errors = createInterface({ input: stderr });
  closed.push(new Promise<void>((resolveClose) => output.once("close", () => resolveClose())));
  closed.push(new Promise<void>((resolveClose) => errors.once("close", () => resolveClose())));
  const handleLine = (line: string): void => {
    logs.push(line);
    if (settled) {
      return;
    }
    const address = listeningAddress(line);
    if (address !== undefined) {
      settled = true;
      resolveAddress(address);
    }
  };
  output.on("line", handleLine);
  errors.on("line", handleLine);
  child.once("error", (error) => {
    if (!settled) {
      settled = true;
      rejectAddress(new Error(`server process error: ${error.message}`));
    }
  });
  child.once("exit", (code, signal) => {
    if (!settled) {
      settled = true;
      rejectAddress(
        new Error(
          `server exited before listening with code=${String(code)} signal=${String(signal)}`,
        ),
      );
    }
  });
  let timer: NodeJS.Timeout | undefined;
  const deadline = new Promise<never>((_resolve, reject) => {
    timer = setTimeout(() => {
      if (!settled) {
        settled = true;
        child.kill();
        reject(new Error("timed out waiting for the server listening log"));
      }
    }, 120_000);
  });
  try {
    const address = await Promise.race([addressPromise, deadline]);
    if (timer !== undefined) {
      clearTimeout(timer);
    }
    return {
      child,
      baseUrl: `http://${address}`,
      logs,
      closed,
    };
  } catch (error) {
    if (timer !== undefined) {
      clearTimeout(timer);
    }
    child.kill();
    throw error;
  }
}

async function stopServer(server: ServerProcess): Promise<string> {
  const { child } = server;
  if (child.exitCode === null && child.signalCode === null) {
    const exited = new Promise<void>((resolveExit) => {
      child.once("exit", () => resolveExit());
    });
    child.kill();
    const timer = setTimeout(() => {
      if (child.exitCode === null) {
        child.kill("SIGKILL");
      }
    }, 5_000);
    await exited;
    clearTimeout(timer);
  }
  await Promise.all(server.closed);
  return server.logs.join("\n");
}

async function api(
  baseUrl: string,
  method: string,
  path: string,
  headers: Record<string, string>,
  body: unknown,
): Promise<ApiResponse> {
  const requestHeaders: Record<string, string> = { ...headers };
  if (body !== undefined) {
    requestHeaders["Content-Type"] = "application/json";
  }
  const response = await fetch(`${baseUrl}${path}`, {
    method,
    headers: requestHeaders,
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(30_000),
  });
  const text = await response.text();
  let value: unknown = undefined;
  if (text.length > 0) {
    value = JSON.parse(text) as unknown;
  }
  return {
    status: response.status,
    contentType: response.headers.get("content-type"),
    value,
  };
}

function runFixture(argumentsList: string[]): void {
  const result = spawnSync(fixtureBin, argumentsList, {
    cwd: repoRoot,
    env: process.env,
    encoding: "utf8",
  });
  if (result.error !== undefined) {
    throw new Error(`failed to start fixture helper: ${result.error.message}`);
  }
  if (result.status !== 0) {
    throw new Error(
      `fixture helper failed with status ${String(result.status)}: ${result.stderr.slice(-1000)}`,
    );
  }
}

const targetDir = cargoTargetDir();
const executableSuffix = process.platform === "win32" ? ".exe" : "";
runCargo(["build", "--quiet", "-p", "jixia-server"]);
runCargo(["build", "--quiet", "-p", "jixia-kernel", "--example", "wave0_fixture"]);
runCargo(["build", "--quiet", "-p", "jixia-contracts", "--example", "live_verdicts"]);
const serverBin = join(targetDir, "debug", `jixia-server${executableSuffix}`);
const fixtureBin = join(targetDir, "debug", "examples", `wave0_fixture${executableSuffix}`);
const verdictBin = join(targetDir, "debug", "examples", `live_verdicts${executableSuffix}`);

const migratorUrl = requiredEnv("MIGRATOR_DATABASE_URL");
const databaseUrl = requiredEnv("DATABASE_URL");
const appPassword = requiredEnv("JIXIA_APP_PASSWORD");
const systemToken = requiredEnv("JIXIA_SYSTEM_TOKEN");
const tokenPepper = requiredEnv("JIXIA_TOKEN_PEPPER");
const serverEnv: NodeJS.ProcessEnv = {
  ...process.env,
  JIXIA_SERVER_ADDR: "127.0.0.1:0",
  JIXIA_LOG: "info",
  MIGRATOR_DATABASE_URL: migratorUrl,
  DATABASE_URL: databaseUrl,
  JIXIA_APP_PASSWORD: appPassword,
  JIXIA_SYSTEM_TOKEN: systemToken,
  JIXIA_TOKEN_PEPPER: tokenPepper,
};
for (const name of [
  "JIXIA_BOOTSTRAP_TENANT_SLUG",
  "JIXIA_BOOTSTRAP_ADMIN_EMAIL",
  "JIXIA_BOOTSTRAP_ADMIN_PASSWORD",
  "JIXIA_BOOTSTRAP_TENANT_NAME",
  "JIXIA_BOOTSTRAP_ADMIN_DISPLAY_NAME",
]) {
  delete serverEnv[name];
}

const exchanges: Exchange[] = [];
function recordExchange(
  id: string,
  schema: string,
  response: ApiResponse,
  expectedStatus: number,
  expectedContentType: string | null,
): ApiResponse {
  if (response.status !== expectedStatus) {
    throw new Error(
      `${id}: expected HTTP ${expectedStatus}, got ${response.status}`,
    );
  }
  if (expectedContentType !== null) {
    const actual = (response.contentType ?? "").split(";")[0]?.trim() ?? "";
    if (actual !== expectedContentType) {
      throw new Error(
        `${id}: expected content-type ${expectedContentType}, got ${actual}`,
      );
    }
  }
  if (schema !== "none") {
    exchanges.push({ id, schema, value: response.value });
  }
  return response;
}

async function main(): Promise<void> {
  const nonce = `${String(process.pid)}-${String(Date.now())}`;
  const adminPassword = `Live-Differential-P@ss-${nonce}`;
  const slugA = `live-a-${nonce}`;
  const slugB = `live-b-${nonce}`;
  const slugC = `live-c-${nonce}`;
  const emailA = `live-admin-a-${nonce}@example.com`;
  const emailB = `live-admin-b-${nonce}@example.com`;
  const emailC = `live-register-${nonce}@example.com`;
  const systemAuth = `Bearer ${systemToken}`;
  const idempotencyKey = `live-create-${nonce}`;
  const server = await startServer(serverEnv);
  const baseUrl = server.baseUrl;
  const tokens: string[] = [];
  try {
    const bodyA = {
      slug: slugA,
      name: "Live Differential Tenant A",
      initial_admin: {
        email: emailA,
        display_name: "Live Admin A",
        password: adminPassword,
      },
    };
    const createdA = recordExchange(
      "system_create_with_admin",
      "system-tenant-create-response",
      await api(
        baseUrl,
        "POST",
        "/api/v1/system/tenants",
        {
          Authorization: systemAuth,
          "Idempotency-Key": idempotencyKey,
        },
        bodyA,
      ),
      201,
      "application/json",
    );
    const createdAObject = objectValue(createdA.value, "createdA");
    const tenantAId = stringField(
      objectValue(createdAObject["tenant"], "tenantA"),
      "id",
      "tenantA",
    );
    recordExchange(
      "system_create_replay",
      "system-tenant-create-response",
      await api(
        baseUrl,
        "POST",
        "/api/v1/system/tenants",
        {
          Authorization: systemAuth,
          "Idempotency-Key": idempotencyKey,
        },
        bodyA,
      ),
      201,
      "application/json",
    );
    recordExchange(
      "idempotency_conflict",
      "problem",
      await api(
        baseUrl,
        "POST",
        "/api/v1/system/tenants",
        {
          Authorization: systemAuth,
          "Idempotency-Key": idempotencyKey,
        },
        { ...bodyA, name: "Different Live Tenant" },
      ),
      409,
      "application/problem+json",
    );

    const bodyB = { slug: slugB, name: "Live Differential Tenant B" };
    const createdB = recordExchange(
      "system_create_no_admin",
      "system-tenant-create-response",
      await api(
        baseUrl,
        "POST",
        "/api/v1/system/tenants",
        { Authorization: systemAuth },
        bodyB,
      ),
      201,
      "application/json",
    );
    const createdBObject = objectValue(createdB.value, "createdB");
    if (
      createdBObject["personal_organization"] !== null ||
      createdBObject["initial_admin_principal"] !== null
    ) {
      throw new Error("tenant without initial_admin must return explicit nulls");
    }
    const tenantBId = stringField(
      objectValue(createdBObject["tenant"], "tenantB"),
      "id",
      "tenantB",
    );
    recordExchange(
      "system_get_tenant",
      "tenant",
      await api(
        baseUrl,
        "GET",
        `/api/v1/system/tenants/${tenantBId}`,
        { Authorization: systemAuth },
        undefined,
      ),
      200,
      "application/json",
    );
    recordExchange(
      "system_get_missing",
      "problem",
      await api(
        baseUrl,
        "GET",
        "/api/v1/system/tenants/tnt_01900000-0000-7000-8000-000000000001",
        { Authorization: systemAuth },
        undefined,
      ),
      404,
      "application/problem+json",
    );
    recordExchange(
      "system_unauthorized",
      "problem",
      await api(
        baseUrl,
        "GET",
        `/api/v1/system/tenants/${tenantBId}`,
        {},
        undefined,
      ),
      401,
      "application/problem+json",
    );

    const bootstrapBody = {
      email: emailB,
      display_name: "Live Admin B",
      password: adminPassword,
    };
    recordExchange(
      "bootstrap_admin",
      "principal",
      await api(
        baseUrl,
        "POST",
        `/api/v1/system/tenants/${tenantBId}/bootstrap-admin`,
        { Authorization: systemAuth },
        bootstrapBody,
      ),
      201,
      "application/json",
    );
    recordExchange(
      "bootstrap_admin_conflict",
      "problem",
      await api(
        baseUrl,
        "POST",
        `/api/v1/system/tenants/${tenantBId}/bootstrap-admin`,
        { Authorization: systemAuth },
        bootstrapBody,
      ),
      409,
      "application/problem+json",
    );
    recordExchange(
      "register_disallowed",
      "problem",
      await api(
        baseUrl,
        "POST",
        "/api/v1/auth/register",
        {},
        {
          tenant_slug: slugB,
          email: `blocked-${nonce}@example.com`,
          password: adminPassword,
          display_name: "Blocked Live User",
        },
      ),
      403,
      "application/problem+json",
    );

    const loginResponse = await api(
      baseUrl,
      "POST",
      "/api/v1/auth/login",
      {},
      { tenant_slug: slugA, email: emailA, password: adminPassword },
    );
    const loginValue = recordExchange(
      "login",
      "auth-session-response",
      loginResponse,
      200,
      "application/json",
    );
    const loginToken = stringField(
      objectValue(loginValue.value, "login"),
      "access_token",
      "login",
    );
    tokens.push(loginToken);
    recordExchange(
      "auth_me",
      "principal",
      await api(
        baseUrl,
        "GET",
        "/api/v1/auth/me",
        { Authorization: `Bearer ${loginToken}` },
        undefined,
      ),
      200,
      "application/json",
    );
    recordExchange(
      "logout",
      "none",
      await api(
        baseUrl,
        "POST",
        "/api/v1/auth/logout",
        {
          Authorization: `Bearer ${loginToken}`,
          "Idempotency-Key": `live-logout-${nonce}`,
        },
        undefined,
      ),
      204,
      null,
    );
    recordExchange(
      "auth_me_revoked",
      "problem",
      await api(
        baseUrl,
        "GET",
        "/api/v1/auth/me",
        { Authorization: `Bearer ${loginToken}` },
        undefined,
      ),
      401,
      "application/problem+json",
    );

    recordExchange(
      "system_create_register_tenant",
      "system-tenant-create-response",
      await api(
        baseUrl,
        "POST",
        "/api/v1/system/tenants",
        { Authorization: systemAuth },
        { slug: slugC, name: "Live Registration Tenant" },
      ),
      201,
      "application/json",
    );
    runFixture(["enable-registration", slugC]);
    const registerValue = recordExchange(
      "register",
      "auth-session-response",
      await api(
        baseUrl,
        "POST",
        "/api/v1/auth/register",
        { "Idempotency-Key": `live-register-${nonce}` },
        {
          tenant_slug: slugC,
          email: emailC,
          password: adminPassword,
          display_name: "Live Registered User",
        },
      ),
      201,
      "application/json",
    );
    tokens.push(
      stringField(
        objectValue(registerValue.value, "register"),
        "access_token",
        "register",
      ),
    );
    recordExchange(
      "validation_unknown_field",
      "problem",
      await api(
        baseUrl,
        "POST",
        "/api/v1/auth/login",
        {},
        {
          tenant_slug: slugA,
          email: emailA,
          password: adminPassword,
          unknown: true,
        },
      ),
      400,
      "application/problem+json",
    );
    if (tenantAId.length === 0) {
      throw new Error("tenant id must not be empty");
    }
    runFixture(["verify-idempotency-safe"]);
  } finally {
    const logs = await stopServer(server);
    const secrets = [
      systemToken,
      tokenPepper,
      appPassword,
      adminPassword,
      ...tokens,
    ];
    for (const secret of secrets) {
      if (logs.includes(secret)) {
        throw new Error("live server logs leaked a credential or token");
      }
    }
  }

  const rustInput = exchanges
    .map((exchange) =>
      JSON.stringify({
        id: exchange.id,
        schema: exchange.schema,
        value: exchange.value,
      }),
    )
    .join("\n");
  const rustRun = spawnSync(verdictBin, [], {
    cwd: repoRoot,
    input: `${rustInput}\n`,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  if (rustRun.error !== undefined) {
    throw new Error(`failed to start live verdict example: ${rustRun.error.message}`);
  }
  if (rustRun.status !== 0) {
    throw new Error(
      `live verdict example failed with status ${String(rustRun.status)}: ${rustRun.stderr.slice(-2000)}`,
    );
  }
  const rustVerdicts = new Map<string, RustVerdict>();
  for (const line of rustRun.stdout.split(/\r?\n/)) {
    if (line.trim().length === 0) {
      continue;
    }
    const parsed: unknown = JSON.parse(line);
    const record = objectValue(parsed, "rust verdict");
    const verdict: RustVerdict = {
      id: stringField(record, "id", "rust verdict"),
      schema: stringField(record, "schema", "rust verdict"),
      accept: record["accept"] === true,
    };
    rustVerdicts.set(verdict.id, verdict);
  }

  const ajv = new Ajv2020({
    allErrors: true,
    strict: true,
    allowUnionTypes: true,
  });
  addFormats(ajv);
  for (const filename of readdirSync(schemaDir)
    .filter((name) => name.endsWith(".schema.json"))
    .sort()) {
    const document: unknown = JSON.parse(
      readFileSync(join(schemaDir, filename), "utf8"),
    );
    ajv.addSchema(objectValue(document, filename));
  }
  const errorCodes = [
    "UNAUTHENTICATED",
    "FORBIDDEN",
    "NOT_FOUND",
    "VALIDATION_FAILED",
    "CONFLICT",
    "IDEMPOTENCY_KEY_CONFLICT",
    "INVALID_STATE_TRANSITION",
    "RATE_LIMITED",
    "PRECONDITION_FAILED",
    "INTERNAL_ERROR",
  ] as const;
  const problemAjv = ajv.compile({
    type: "object",
    additionalProperties: false,
    required: ["type", "title", "status", "code"],
    properties: {
      type: { type: "string" },
      title: { type: "string" },
      status: { type: "integer", minimum: 100, maximum: 599 },
      code: { type: "string", enum: [...errorCodes] },
      detail: { type: "string" },
      instance: { type: "string" },
      trace_id: { type: "string" },
      errors: {
        type: "array",
        items: {
          type: "object",
          additionalProperties: false,
          required: ["field", "message"],
          properties: {
            field: { type: "string" },
            message: { type: "string" },
            code: { type: "string", enum: [...errorCodes] },
          },
        },
      },
    },
  });
  const errorCodeZod = z.enum(errorCodes);
  const errorDetailZod = z
    .object({
      field: z.string(),
      message: z.string(),
      code: errorCodeZod.optional(),
    })
    .strict();
  const problemZod = z
    .object({
      type: z.string(),
      title: z.string(),
      status: z.number().int().min(100).max(599),
      code: errorCodeZod,
      detail: z.string().optional(),
      instance: z.string().optional(),
      trace_id: z.string().optional(),
      errors: z.array(errorDetailZod).optional(),
    })
    .strict();
  const zodSchemas: Record<string, SafeParser> = schemaRegistry;
  const failures: string[] = [];
  let accepted = 0;
  let problemCount = 0;
  const schemaSet = new Set<string>();
  for (const exchange of exchanges) {
    schemaSet.add(exchange.schema);
    const rustVerdict = rustVerdicts.get(exchange.id);
    if (rustVerdict === undefined) {
      failures.push(`${exchange.id}: missing rust verdict`);
      continue;
    }
    let ajvAccept = false;
    let zodAccept = false;
    if (exchange.schema === "problem") {
      problemCount += 1;
      ajvAccept = problemAjv(exchange.value) === true;
      zodAccept = problemZod.safeParse(exchange.value).success;
    } else {
      const validator = ajv.getSchema(
        `https://schemas.jixia.dev/v1/${exchange.schema}.schema.json`,
      );
      ajvAccept = validator !== undefined && validator(exchange.value) === true;
      const zodSchema = zodSchemas[exchange.schema];
      if (zodSchema !== undefined) {
        zodAccept = zodSchema.safeParse(exchange.value).success;
      }
    }
    const rustAccept = rustVerdict.accept && rustVerdict.schema === exchange.schema;
    if (!(ajvAccept && zodAccept && rustAccept)) {
      failures.push(
        `${exchange.id} [${exchange.schema}]: rust=${String(rustAccept)} ajv=${String(ajvAccept)} zod=${String(zodAccept)}`,
      );
    } else {
      accepted += 1;
    }
  }
  if (failures.length > 0) {
    console.error(
      `LIVE_THREE_WAY_DIFFERENTIAL_FAILED exchanges=${String(exchanges.length)} mismatches=${String(failures.length)}`,
    );
    for (const failure of failures.slice(0, 50)) {
      console.error(failure);
    }
    process.exit(1);
  }
  console.log(
    `LIVE_THREE_WAY_DIFFERENTIAL_OK exchanges=${String(exchanges.length)} schemas=${String(schemaSet.size)} problems=${String(problemCount)} engines=3 accepted=${String(accepted)} mismatches=0`,
  );
}

await main();
