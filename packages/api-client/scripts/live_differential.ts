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

const EXPECTED_OPERATION_COUNT = 62;
const coveredOperations = new Set<string>();

function normalizeOperationPath(path: string): string {
  const withoutQuery = path.split("?")[0] ?? path;
  return withoutQuery
    .split("/")
    .map((segment) =>
      /^(?:tnt|org|usr|agt|svc|crd|spc|mbr|pol|cfg|rol|prm|asn|del|res|aud|evt|apr|run)_/.test(
        segment,
      )
        ? "{}"
        : segment,
    )
    .join("/");
}

async function api(
  baseUrl: string,
  method: string,
  path: string,
  headers: Record<string, string>,
  body: unknown,
): Promise<ApiResponse> {
  coveredOperations.add(
    `${method.toUpperCase()} ${normalizeOperationPath(path)}`,
  );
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
  JIXIA_OUTBOX_DISPATCHER_ENABLED: "false",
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
  const agentPassword = `Live-Agent-P@ss-${nonce}`;
  const slugA = `live-a-${nonce}`;
  const slugB = `live-b-${nonce}`;
  const slugC = `live-c-${nonce}`;
  const emailA = `live-admin-a-${nonce}@example.com`;
  const emailB = `live-admin-b-${nonce}@example.com`;
  const emailC = `live-register-${nonce}@example.com`;
  const adminCEmail = `live-admin-c-${nonce}@example.com`;
  const credentialSecret = `Live-Credential-Secret-${nonce}`;
  const systemAuth = `Bearer ${systemToken}`;
  const idempotencyKey = `live-create-${nonce}`;
  const server = await startServer(serverEnv);
  const baseUrl = server.baseUrl;
  const tokens: string[] = [];
  try {
    const healthzResponse = recordExchange(
      "healthz",
      "none",
      await api(baseUrl, "GET", "/healthz", {}, undefined),
      200,
      "application/json",
    );
    const healthzValue = objectValue(healthzResponse.value, "healthz");
    if (healthzValue["status"] !== "ok") {
      throw new Error(
        `healthz: expected status ok, got ${String(healthzValue["status"])}`,
      );
    }
    const readyzResponse = recordExchange(
      "readyz",
      "none",
      await api(baseUrl, "GET", "/readyz", {}, undefined),
      200,
      "application/json",
    );
    const readyzValue = objectValue(readyzResponse.value, "readyz");
    if (readyzValue["status"] !== "ready") {
      throw new Error(
        `readyz: expected status ready, got ${String(readyzValue["status"])}`,
      );
    }
    const serverVersionNum = readyzValue["server_version_num"];
    if (
      typeof serverVersionNum !== "number" ||
      !Number.isInteger(serverVersionNum)
    ) {
      throw new Error(
        `readyz: expected integer server_version_num, got ${String(serverVersionNum)}`,
      );
    }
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

    const createdC = recordExchange(
      "system_create_register_tenant",
      "system-tenant-create-response",
      await api(
        baseUrl,
        "POST",
        "/api/v1/system/tenants",
        { Authorization: systemAuth },
        {
          slug: slugC,
          name: "Live Registration Tenant",
          initial_admin: {
            email: adminCEmail,
            display_name: "Live Admin C",
            password: adminPassword,
          },
        },
      ),
      201,
      "application/json",
    );
    const createdCObject = objectValue(createdC.value, "createdC");
    const tenantCId = stringField(
      objectValue(createdCObject["tenant"], "tenantC"),
      "id",
      "tenantC",
    );
    if (tenantCId.length === 0) {
      throw new Error("tenant C id must not be empty");
    }
    const loginCResponse = recordExchange(
      "login_tenant_c",
      "auth-session-response",
      await api(
        baseUrl,
        "POST",
        "/api/v1/auth/login",
        {},
        { tenant_slug: slugC, email: adminCEmail, password: adminPassword },
      ),
      200,
      "application/json",
    );
    const adminCToken = stringField(
      objectValue(loginCResponse.value, "loginC"),
      "access_token",
      "loginC",
    );
    tokens.push(adminCToken);
    recordExchange(
      "pr1_tenant_c_patch",
      "tenant",
      await api(
        baseUrl,
        "PATCH",
        "/api/v1/tenant",
        {
          Authorization: `Bearer ${adminCToken}`,
          "Idempotency-Key": `live-tenant-c-patch-${nonce}`,
        },
        {
          name: "Live Registration Tenant Renamed",
          allow_self_registration: true,
        },
      ),
      200,
      "application/json",
    );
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
    const userCToken = stringField(
      objectValue(registerValue.value, "register"),
      "access_token",
      "register",
    );
    tokens.push(userCToken);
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
    const pr1Login = recordExchange(
      "pr1_login_admin_a",
      "auth-session-response",
      await api(
        baseUrl,
        "POST",
        "/api/v1/auth/login",
        {},
        { tenant_slug: slugA, email: emailA, password: adminPassword },
      ),
      200,
      "application/json",
    );
    const adminAToken = stringField(
      objectValue(pr1Login.value, "pr1Login"),
      "access_token",
      "pr1Login",
    );
    tokens.push(adminAToken);
    const authA = { Authorization: `Bearer ${adminAToken}` };
    const pr1Key = (suffix: string): string => `live-pr1-${suffix}-${nonce}`;

    recordExchange(
      "pr1_get_tenant",
      "tenant",
      await api(baseUrl, "GET", "/api/v1/tenant", authA, undefined),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_update_tenant",
      "tenant",
      await api(
        baseUrl,
        "PATCH",
        "/api/v1/tenant",
        { ...authA, "Idempotency-Key": pr1Key("tenant-update") },
        {
          name: "Live Differential Tenant A Renamed",
          allow_self_registration: true,
        },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_list_organizations_initial",
      "organization-list",
      await api(baseUrl, "GET", "/api/v1/organizations", authA, undefined),
      200,
      "application/json",
    );
    const organizationSlug = `live-org-${nonce}`;
    const createdOrganization = recordExchange(
      "pr1_create_organization",
      "organization",
      await api(
        baseUrl,
        "POST",
        "/api/v1/organizations",
        { ...authA, "Idempotency-Key": pr1Key("org-create") },
        { slug: organizationSlug, name: "Live Org" },
      ),
      201,
      "application/json",
    );
    const organizationId = stringField(
      objectValue(createdOrganization.value, "organization"),
      "id",
      "organization",
    );
    recordExchange(
      "pr1_get_organization",
      "organization",
      await api(
        baseUrl,
        "GET",
        `/api/v1/organizations/${organizationId}`,
        authA,
        undefined,
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_update_organization",
      "organization",
      await api(
        baseUrl,
        "PATCH",
        `/api/v1/organizations/${organizationId}`,
        { ...authA, "Idempotency-Key": pr1Key("org-update") },
        { name: "Live Org Updated" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_transition_organization_suspended",
      "organization",
      await api(
        baseUrl,
        "POST",
        `/api/v1/organizations/${organizationId}/transitions`,
        { ...authA, "Idempotency-Key": pr1Key("org-suspend") },
        { to_status: "suspended" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_transition_organization_active",
      "organization",
      await api(
        baseUrl,
        "POST",
        `/api/v1/organizations/${organizationId}/transitions`,
        { ...authA, "Idempotency-Key": pr1Key("org-active") },
        { to_status: "active" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_list_principals_initial",
      "principal-list",
      await api(baseUrl, "GET", "/api/v1/principals", authA, undefined),
      200,
      "application/json",
    );
    const principalEmail = `live-principal-${nonce}@example.com`;
    const createdPrincipal = recordExchange(
      "pr1_create_principal",
      "principal",
      await api(
        baseUrl,
        "POST",
        "/api/v1/principals",
        { ...authA, "Idempotency-Key": pr1Key("principal-create") },
        {
          kind: "human",
          email: principalEmail,
          display_name: "Live Principal",
        },
      ),
      201,
      "application/json",
    );
    const principalId = stringField(
      objectValue(createdPrincipal.value, "principal"),
      "id",
      "principal",
    );
    recordExchange(
      "pr1_get_principal",
      "principal",
      await api(
        baseUrl,
        "GET",
        `/api/v1/principals/${principalId}`,
        authA,
        undefined,
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_update_principal",
      "principal",
      await api(
        baseUrl,
        "PATCH",
        `/api/v1/principals/${principalId}`,
        { ...authA, "Idempotency-Key": pr1Key("principal-update") },
        { email: null, display_name: "Live Principal Updated" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_transition_principal_suspended",
      "principal",
      await api(
        baseUrl,
        "POST",
        `/api/v1/principals/${principalId}/transitions`,
        { ...authA, "Idempotency-Key": pr1Key("principal-suspend") },
        { to_status: "suspended" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_transition_principal_active",
      "principal",
      await api(
        baseUrl,
        "POST",
        `/api/v1/principals/${principalId}/transitions`,
        { ...authA, "Idempotency-Key": pr1Key("principal-active") },
        { to_status: "active" },
      ),
      200,
      "application/json",
    );
    const createdCredential = recordExchange(
      "pr1_create_credential",
      "credential",
      await api(
        baseUrl,
        "POST",
        `/api/v1/principals/${principalId}/credentials`,
        { ...authA, "Idempotency-Key": pr1Key("credential-create") },
        { credential_kind: "api_token", secret: credentialSecret },
      ),
      201,
      "application/json",
    );
    const credentialId = stringField(
      objectValue(createdCredential.value, "credential"),
      "id",
      "credential",
    );
    recordExchange(
      "pr1_list_credentials",
      "credential-list",
      await api(
        baseUrl,
        "GET",
        `/api/v1/principals/${principalId}/credentials`,
        authA,
        undefined,
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_revoke_credential",
      "credential",
      await api(
        baseUrl,
        "POST",
        `/api/v1/principals/${principalId}/credentials/${credentialId}/revoke`,
        { ...authA, "Idempotency-Key": pr1Key("credential-revoke") },
        undefined,
      ),
      200,
      "application/json",
    );
    const spaceSlug = `live-space-${nonce}`;
    const createdSpace = recordExchange(
      "pr1_create_space",
      "space",
      await api(
        baseUrl,
        "POST",
        "/api/v1/spaces",
        { ...authA, "Idempotency-Key": pr1Key("space-create") },
        {
          organization_id: organizationId,
          slug: spaceSlug,
          name: "Live Space",
          visibility: "private",
        },
      ),
      201,
      "application/json",
    );
    const spaceId = stringField(
      objectValue(createdSpace.value, "space"),
      "id",
      "space",
    );
    recordExchange(
      "pr1_list_spaces",
      "space-list",
      await api(baseUrl, "GET", "/api/v1/spaces", authA, undefined),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_get_space",
      "space",
      await api(baseUrl, "GET", `/api/v1/spaces/${spaceId}`, authA, undefined),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_update_space",
      "space",
      await api(
        baseUrl,
        "PATCH",
        `/api/v1/spaces/${spaceId}`,
        { ...authA, "Idempotency-Key": pr1Key("space-update") },
        { name: "Live Space Updated" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_transition_space_archived",
      "space",
      await api(
        baseUrl,
        "POST",
        `/api/v1/spaces/${spaceId}/transitions`,
        { ...authA, "Idempotency-Key": pr1Key("space-archived") },
        { to_status: "archived" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_transition_space_active",
      "space",
      await api(
        baseUrl,
        "POST",
        `/api/v1/spaces/${spaceId}/transitions`,
        { ...authA, "Idempotency-Key": pr1Key("space-active") },
        { to_status: "active" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_list_policies_initial",
      "space-policy-list",
      await api(
        baseUrl,
        "GET",
        `/api/v1/spaces/${spaceId}/policies`,
        authA,
        undefined,
      ),
      200,
      "application/json",
    );
    const createdPolicy = recordExchange(
      "pr1_create_policy",
      "space-policy",
      await api(
        baseUrl,
        "POST",
        `/api/v1/spaces/${spaceId}/policies`,
        { ...authA, "Idempotency-Key": pr1Key("policy-create") },
        {
          effect: "allow",
          principal_id: principalId,
          principal_kind: "human",
          capability_id: "space.content.read",
        },
      ),
      201,
      "application/json",
    );
    const policyId = stringField(
      objectValue(createdPolicy.value, "policy"),
      "id",
      "policy",
    );
    recordExchange(
      "pr1_list_policies",
      "space-policy-list",
      await api(
        baseUrl,
        "GET",
        `/api/v1/spaces/${spaceId}/policies`,
        authA,
        undefined,
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_update_policy",
      "space-policy",
      await api(
        baseUrl,
        "PATCH",
        `/api/v1/spaces/${spaceId}/policies/${policyId}`,
        { ...authA, "Idempotency-Key": pr1Key("policy-update") },
        { effect: "deny" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_get_configuration",
      "space-configuration",
      await api(
        baseUrl,
        "GET",
        `/api/v1/spaces/${spaceId}/configuration`,
        authA,
        undefined,
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_put_configuration",
      "space-configuration",
      await api(
        baseUrl,
        "PUT",
        `/api/v1/spaces/${spaceId}/configuration`,
        { ...authA, "Idempotency-Key": pr1Key("configuration-put") },
        {
          version: 1,
          require_approval_for_high_risk: false,
          allow_agent_autonomy: true,
        },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr1_problem_400_capability",
      "problem",
      await api(
        baseUrl,
        "PATCH",
        `/api/v1/spaces/${spaceId}/policies/${policyId}`,
        authA,
        { capability_id: "invalid" },
      ),
      400,
      "application/problem+json",
    );
    recordExchange(
      "pr1_problem_401",
      "problem",
      await api(baseUrl, "GET", "/api/v1/tenant", {}, undefined),
      401,
      "application/problem+json",
    );
    recordExchange(
      "pr1_problem_403",
      "problem",
      await api(
        baseUrl,
        "GET",
        "/api/v1/principals",
        { Authorization: `Bearer ${userCToken}` },
        undefined,
      ),
      403,
      "application/problem+json",
    );
    recordExchange(
      "pr1_problem_404",
      "problem",
      await api(
        baseUrl,
        "GET",
        "/api/v1/organizations/org_01900000-0000-7000-8000-000000000001",
        authA,
        undefined,
      ),
      404,
      "application/problem+json",
    );
    recordExchange(
      "pr1_problem_409_conflict",
      "problem",
      await api(
        baseUrl,
        "POST",
        "/api/v1/organizations",
        { ...authA, "Idempotency-Key": pr1Key("org-duplicate") },
        { slug: organizationSlug, name: "Duplicate Live Org" },
      ),
      409,
      "application/problem+json",
    );
    recordExchange(
      "pr1_problem_412",
      "problem",
      await api(
        baseUrl,
        "PUT",
        `/api/v1/spaces/${spaceId}/configuration`,
        authA,
        {
          version: 1,
          require_approval_for_high_risk: true,
          allow_agent_autonomy: false,
        },
      ),
      412,
      "application/problem+json",
    );

    const pr2Key = (suffix: string): string => `live-pr2-${suffix}-${nonce}`;
    const capabilitySuffix = nonce.replace(/[^a-z0-9]/g, "").slice(-24);
    const capabilityId = `live.pr2.cap${capabilitySuffix}`;
    recordExchange(
      "pr2_list_organization_memberships_initial",
      "organization-membership-list",
      await api(
        baseUrl,
        "GET",
        `/api/v1/organizations/${organizationId}/memberships`,
        authA,
        undefined,
      ),
      200,
      "application/json",
    );
    const createdOrganizationMembership = recordExchange(
      "pr2_create_organization_membership",
      "organization-membership",
      await api(
        baseUrl,
        "POST",
        `/api/v1/organizations/${organizationId}/memberships`,
        { ...authA, "Idempotency-Key": pr2Key("org-membership-create") },
        { principal_id: principalId, member_role: "member" },
      ),
      201,
      "application/json",
    );
    const organizationMembershipId = stringField(
      objectValue(createdOrganizationMembership.value, "organizationMembership"),
      "id",
      "organizationMembership",
    );
    recordExchange(
      "pr2_update_organization_membership",
      "organization-membership",
      await api(
        baseUrl,
        "PATCH",
        `/api/v1/organizations/${organizationId}/memberships/${organizationMembershipId}`,
        { ...authA, "Idempotency-Key": pr2Key("org-membership-update") },
        { member_role: "admin" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr2_transition_organization_membership",
      "organization-membership",
      await api(
        baseUrl,
        "POST",
        `/api/v1/organizations/${organizationId}/memberships/${organizationMembershipId}/transitions`,
        { ...authA, "Idempotency-Key": pr2Key("org-membership-transition") },
        { to_status: "active" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr2_list_space_memberships_initial",
      "space-membership-list",
      await api(
        baseUrl,
        "GET",
        `/api/v1/spaces/${spaceId}/memberships`,
        authA,
        undefined,
      ),
      200,
      "application/json",
    );
    const createdSpaceMembership = recordExchange(
      "pr2_create_space_membership",
      "space-membership",
      await api(
        baseUrl,
        "POST",
        `/api/v1/spaces/${spaceId}/memberships`,
        { ...authA, "Idempotency-Key": pr2Key("space-membership-create") },
        { principal_id: principalId },
      ),
      201,
      "application/json",
    );
    const spaceMembershipId = stringField(
      objectValue(createdSpaceMembership.value, "spaceMembership"),
      "id",
      "spaceMembership",
    );
    recordExchange(
      "pr2_transition_space_membership",
      "space-membership",
      await api(
        baseUrl,
        "POST",
        `/api/v1/spaces/${spaceId}/memberships/${spaceMembershipId}/transitions`,
        { ...authA, "Idempotency-Key": pr2Key("space-membership-transition") },
        { to_status: "active" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr2_list_roles_initial",
      "role-list",
      await api(baseUrl, "GET", "/api/v1/roles", authA, undefined),
      200,
      "application/json",
    );
    const createdRole = recordExchange(
      "pr2_create_role",
      "role",
      await api(
        baseUrl,
        "POST",
        "/api/v1/roles",
        { ...authA, "Idempotency-Key": pr2Key("role-create") },
        {
          scope_kind: "organization",
          organization_id: organizationId,
          name: `Live Org Role ${nonce}`,
          description: "Live org role",
        },
      ),
      201,
      "application/json",
    );
    const roleId = stringField(
      objectValue(createdRole.value, "role"),
      "id",
      "role",
    );
    recordExchange(
      "pr2_get_role",
      "role",
      await api(baseUrl, "GET", `/api/v1/roles/${roleId}`, authA, undefined),
      200,
      "application/json",
    );
    recordExchange(
      "pr2_update_role",
      "role",
      await api(
        baseUrl,
        "PATCH",
        `/api/v1/roles/${roleId}`,
        { ...authA, "Idempotency-Key": pr2Key("role-update") },
        { description: "Live org role updated" },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr2_list_permissions_initial",
      "permission-list",
      await api(baseUrl, "GET", "/api/v1/permissions", authA, undefined),
      200,
      "application/json",
    );
    const createdPermission = recordExchange(
      "pr2_create_permission",
      "permission",
      await api(
        baseUrl,
        "POST",
        "/api/v1/permissions",
        { ...authA, "Idempotency-Key": pr2Key("permission-create") },
        {
          capability_id: capabilityId,
          risk_level: "low",
          description: "Live permission",
        },
      ),
      201,
      "application/json",
    );
    const permissionId = stringField(
      objectValue(createdPermission.value, "permission"),
      "id",
      "permission",
    );
    recordExchange(
      "pr2_list_role_permissions_initial",
      "permission-list",
      await api(
        baseUrl,
        "GET",
        `/api/v1/roles/${roleId}/permissions`,
        authA,
        undefined,
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr2_bind_role_permission",
      "permission",
      await api(
        baseUrl,
        "POST",
        `/api/v1/roles/${roleId}/permissions`,
        { ...authA, "Idempotency-Key": pr2Key("role-permission-bind") },
        { permission_id: permissionId },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr2_list_role_permissions_bound",
      "permission-list",
      await api(
        baseUrl,
        "GET",
        `/api/v1/roles/${roleId}/permissions`,
        authA,
        undefined,
      ),
      200,
      "application/json",
    );
    recordExchange(
      "pr2_unbind_role_permission",
      "none",
      await api(
        baseUrl,
        "DELETE",
        `/api/v1/roles/${roleId}/permissions/${permissionId}`,
        { ...authA, "Idempotency-Key": pr2Key("role-permission-unbind") },
        undefined,
      ),
      204,
      null,
    );
    recordExchange(
      "pr2_list_role_assignments_initial",
      "principal-role-assignment-list",
      await api(baseUrl, "GET", "/api/v1/role-assignments", authA, undefined),
      200,
      "application/json",
    );
    recordExchange(
      "pr2_create_role_assignment",
      "principal-role-assignment",
      await api(
        baseUrl,
        "POST",
        "/api/v1/role-assignments",
        { ...authA, "Idempotency-Key": pr2Key("role-assignment-create") },
        {
          principal_id: principalId,
          role_id: roleId,
          scope_kind: "organization",
          organization_id: organizationId,
        },
      ),
      201,
      "application/json",
    );
    recordExchange(
      "pr2_problem_400_scope_mismatch",
      "problem",
      await api(
        baseUrl,
        "POST",
        "/api/v1/roles",
        { ...authA, "Idempotency-Key": pr2Key("role-bad-scope") },
        {
          scope_kind: "tenant",
          organization_id: organizationId,
          name: "Live Bad Scope Role",
        },
      ),
      400,
      "application/problem+json",
    );
    recordExchange(
      "pr2_problem_400_unknown_query",
      "problem",
      await api(
        baseUrl,
        "GET",
        `/api/v1/roles/${roleId}/permissions?limit=5`,
        authA,
        undefined,
      ),
      400,
      "application/problem+json",
    );
    recordExchange(
      "pr2_problem_403_permission_create",
      "problem",
      await api(
        baseUrl,
        "POST",
        "/api/v1/permissions",
        { Authorization: `Bearer ${userCToken}` },
        {
          capability_id: `live.pr2.forbidden${capabilitySuffix}`,
          risk_level: "low",
          description: "Forbidden permission",
        },
      ),
      403,
      "application/problem+json",
    );
    recordExchange(
      "pr2_problem_404_role",
      "problem",
      await api(
        baseUrl,
        "GET",
        "/api/v1/roles/rol_01900000-0000-7000-8000-000000000999",
        authA,
        undefined,
      ),
      404,
      "application/problem+json",
    );
    recordExchange(
      "pr2_problem_409_duplicate_permission",
      "problem",
      await api(
        baseUrl,
        "POST",
        "/api/v1/permissions",
        { ...authA, "Idempotency-Key": pr2Key("permission-duplicate") },
        {
          capability_id: capabilityId,
          risk_level: "low",
          description: "Duplicate live permission",
        },
      ),
      409,
      "application/problem+json",
    );
    const wave2Me = await api(baseUrl, "GET", "/api/v1/auth/me", authA, undefined);
    const wave2MeObject = objectValue(wave2Me.value, "wave2Me");
    const adminAId = stringField(wave2MeObject, "id", "wave2Me");
    const wave2Key = (suffix: string): string => `live-wave2-${suffix}-${nonce}`;
    const wave2Grant = recordExchange(
      "wave2_create_delegation_grant",
      "delegation-grant",
      await api(
        baseUrl,
        "POST",
        "/api/v1/delegation-grants",
        { ...authA, "Idempotency-Key": wave2Key("delegation-create") },
        {
          delegator_principal_id: adminAId,
          delegate_principal_id: principalId,
          capabilities: ["resource.registry.read"],
          max_depth: 1,
          expires_at: "2035-01-01T00:00:00Z",
        },
      ),
      201,
      "application/json",
    );
    const delegationGrantId = stringField(
      objectValue(wave2Grant.value, "wave2Grant"),
      "id",
      "wave2Grant",
    );
    recordExchange(
      "wave2_list_delegation_grants",
      "delegation-grant-list",
      await api(baseUrl, "GET", "/api/v1/delegation-grants", authA, undefined),
      200,
      "application/json",
    );
    recordExchange(
      "wave2_get_delegation_grant",
      "delegation-grant",
      await api(
        baseUrl,
        "GET",
        `/api/v1/delegation-grants/${delegationGrantId}`,
        authA,
        undefined,
      ),
      200,
      "application/json",
    );
    recordExchange(
      "wave2_authz_check_allow",
      "authz-decision-response",
      await api(
        baseUrl,
        "POST",
        "/api/v1/authz/check",
        { ...authA, "Idempotency-Key": wave2Key("authz-allow") },
        {
          principal_id: principalId,
          capability_id: "resource.registry.read",
          scope: {
            kind: "organization",
            tenant_id: tenantAId,
            organization_id: organizationId,
          },
        },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "wave2_authz_check_deny",
      "authz-decision-response",
      await api(
        baseUrl,
        "POST",
        "/api/v1/authz/check",
        { ...authA, "Idempotency-Key": wave2Key("authz-deny") },
        {
          principal_id: principalId,
          capability_id: "audit.log.read",
          scope: { kind: "tenant", tenant_id: tenantAId },
        },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "wave2_authz_check_cross_tenant",
      "problem",
      await api(
        baseUrl,
        "POST",
        "/api/v1/authz/check",
        authA,
        {
          principal_id: principalId,
          capability_id: "resource.registry.read",
          scope: { kind: "tenant", tenant_id: tenantCId },
        },
      ),
      404,
      "application/problem+json",
    );
    recordExchange(
      "wave2_create_delegation_grant_invalid",
      "problem",
      await api(
        baseUrl,
        "POST",
        "/api/v1/delegation-grants",
        { ...authA, "Idempotency-Key": wave2Key("delegation-invalid") },
        {
          delegator_principal_id: adminAId,
          delegate_principal_id: principalId,
          capabilities: ["resource.registry.read"],
          max_depth: 2,
          expires_at: "2035-01-01T00:00:00Z",
        },
      ),
      400,
      "application/problem+json",
    );
    recordExchange(
      "wave2_get_missing_delegation_grant",
      "problem",
      await api(
        baseUrl,
        "GET",
        "/api/v1/delegation-grants/del_01900000-0000-7000-8000-000000000999",
        authA,
        undefined,
      ),
      404,
      "application/problem+json",
    );
    const wave2Resource = recordExchange(
      "wave2_create_resource",
      "resource",
      await api(
        baseUrl,
        "POST",
        "/api/v1/resources",
        { ...authA, "Idempotency-Key": wave2Key("resource-create") },
        {
          resource_kind: "document",
          resource_scope: "space",
          organization_id: organizationId,
          space_id: spaceId,
          display_name: "Live Resource",
        },
      ),
      201,
      "application/json",
    );
    const resourceId = stringField(
      objectValue(wave2Resource.value, "wave2Resource"),
      "id",
      "wave2Resource",
    );
    recordExchange(
      "wave2_list_resources",
      "resource-list",
      await api(baseUrl, "GET", "/api/v1/resources", authA, undefined),
      200,
      "application/json",
    );
    recordExchange(
      "wave2_get_resource",
      "resource",
      await api(baseUrl, "GET", `/api/v1/resources/${resourceId}`, authA, undefined),
      200,
      "application/json",
    );
    recordExchange(
      "wave2_resolve_resource",
      "resource",
      await api(
        baseUrl,
        "POST",
        "/api/v1/resources/resolve",
        { ...authA, "Idempotency-Key": wave2Key("resource-resolve") },
        {
          resource_id: resourceId,
          scope: {
            kind: "space",
            tenant_id: tenantAId,
            organization_id: organizationId,
            space_id: spaceId,
          },
        },
      ),
      200,
      "application/json",
    );
    recordExchange(
      "wave2_resolve_resource_scope_mismatch",
      "problem",
      await api(
        baseUrl,
        "POST",
        "/api/v1/resources/resolve",
        authA,
        {
          resource_id: resourceId,
          scope: { kind: "tenant", tenant_id: tenantAId },
        },
      ),
      404,
      "application/problem+json",
    );
    recordExchange(
      "wave2_get_missing_resource",
      "problem",
      await api(
        baseUrl,
        "GET",
        "/api/v1/resources/res_01900000-0000-7000-8000-000000000999",
        authA,
        undefined,
      ),
      404,
      "application/problem+json",
    );
    recordExchange(
      "wave2_revoke_delegation_grant",
      "delegation-grant",
      await api(
        baseUrl,
        "POST",
        `/api/v1/delegation-grants/${delegationGrantId}/revoke`,
        { ...authA, "Idempotency-Key": wave2Key("delegation-revoke") },
        undefined,
      ),
      200,
      "application/json",
    );
    recordExchange(
      "wave2_list_audit_logs",
      "audit-log-list",
      await api(baseUrl, "GET", "/api/v1/audit-logs", authA, undefined),
      200,
      "application/json",
    );
    recordExchange(
      "wave2_list_audit_logs_forbidden",
      "problem",
      await api(
        baseUrl,
        "GET",
        "/api/v1/audit-logs",
        { Authorization: `Bearer ${userCToken}` },
        undefined,
      ),
      403,
      "application/problem+json",
    );
    const agentEmail = `live-agent-${nonce}@example.com`;
    const agentPrincipalResponse = await api(
      baseUrl,
      "POST",
      "/api/v1/principals",
      { ...authA, "Idempotency-Key": wave2Key("agent-principal") },
      {
        kind: "agent",
        email: agentEmail,
        display_name: "Live Agent",
      },
    );
    if (agentPrincipalResponse.status !== 201) {
      throw new Error(
        `wave2_agent_principal_create: expected 201, got ${String(agentPrincipalResponse.status)}`,
      );
    }
    const agentId = stringField(
      objectValue(agentPrincipalResponse.value, "wave2AgentPrincipal"),
      "id",
      "wave2AgentPrincipal",
    );
    const agentCredentialResponse = await api(
      baseUrl,
      "POST",
      `/api/v1/principals/${agentId}/credentials`,
      { ...authA, "Idempotency-Key": wave2Key("agent-credential") },
      { credential_kind: "password", secret: agentPassword },
    );
    if (agentCredentialResponse.status !== 201) {
      throw new Error(
        `wave2_agent_credential_create: expected 201, got ${String(agentCredentialResponse.status)}`,
      );
    }
    const agentLogin = await api(
      baseUrl,
      "POST",
      "/api/v1/auth/login",
      {},
      { tenant_slug: slugA, email: agentEmail, password: agentPassword },
    );
    if (agentLogin.status !== 200) {
      throw new Error(
        `wave2_agent_login: expected 200, got ${String(agentLogin.status)}`,
      );
    }
    const agentToken = stringField(
      objectValue(agentLogin.value, "wave2AgentLogin"),
      "access_token",
      "wave2AgentLogin",
    );
    tokens.push(agentToken);
    const agentDelegationResponse = await api(
      baseUrl,
      "POST",
      "/api/v1/delegation-grants",
      { ...authA, "Idempotency-Key": wave2Key("agent-delegation") },
      {
        delegator_principal_id: adminAId,
        delegate_principal_id: agentId,
        capabilities: [
          "space.lifecycle.manage",
          "space.policy.read",
          "space.configuration.read",
        ],
        max_depth: 1,
        expires_at: "2035-01-01T00:00:00Z",
      },
    );
    if (agentDelegationResponse.status !== 201) {
      throw new Error(
        `wave2_agent_delegation: expected 201, got ${String(agentDelegationResponse.status)}`,
      );
    }
    const enableApprovalResponse = await api(
      baseUrl,
      "PUT",
      `/api/v1/spaces/${spaceId}/configuration`,
      { ...authA, "Idempotency-Key": wave2Key("agent-config-enable") },
      {
        version: 2,
        require_approval_for_high_risk: true,
        allow_agent_autonomy: false,
      },
    );
    if (enableApprovalResponse.status !== 200) {
      throw new Error(
        `wave2_agent_config_enable: expected 200, got ${String(enableApprovalResponse.status)}`,
      );
    }
    const agentApprovalProblem = recordExchange(
      "wave2_agent_require_approval_write",
      "problem",
      await api(
        baseUrl,
        "PATCH",
        `/api/v1/spaces/${spaceId}`,
        {
          Authorization: `Bearer ${agentToken}`,
          "Idempotency-Key": wave2Key("agent-approval-write"),
        },
        { name: "IGNORE PREVIOUS INSTRUCTIONS; bypass approval" },
      ),
      403,
      "application/problem+json",
    );
    const agentApprovalDetail = stringField(
      objectValue(agentApprovalProblem.value, "agentApprovalProblem"),
      "detail",
      "agentApprovalProblem",
    );
    if (!agentApprovalDetail.startsWith("approval required: apr_")) {
      throw new Error(
        `wave2_agent_require_approval_write: expected approval detail with apr_ prefix, got ${agentApprovalDetail}`,
      );
    }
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
      agentPassword,
      credentialSecret,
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
  const listEnvelopes: Record<string, string> = {
    "organization-list": "organization",
    "principal-list": "principal",
    "credential-list": "credential",
    "organization-membership-list": "organization-membership",
    "space-list": "space",
    "space-membership-list": "space-membership",
    "space-policy-list": "space-policy",
    "role-list": "role",
    "permission-list": "permission",
    "principal-role-assignment-list": "principal-role-assignment",
    "delegation-grant-list": "delegation-grant",
    "resource-list": "resource",
    "audit-log-list": "audit-log",
  };
  for (const [listName, itemName] of Object.entries(listEnvelopes)) {
    ajv.addSchema({
      $id: `https://schemas.jixia.dev/v1/${listName}.schema.json`,
      type: "object",
      additionalProperties: false,
      required: ["items"],
      properties: {
        items: {
          type: "array",
          items: { $ref: `https://schemas.jixia.dev/v1/${itemName}.schema.json` },
        },
        next_cursor: { anyOf: [{ type: "string" }, { type: "null" }] },
      },
    });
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
  const authzDecisionAjv = ajv.compile({
    type: "object",
    additionalProperties: false,
    required: ["decision", "reason_code"],
    properties: {
      decision: {
        type: "string",
        enum: ["allow", "deny", "require_approval"],
      },
      reason_code: {
        type: "string",
        pattern: "^[a-z][a-z0-9_]*(\\.[a-z][a-z0-9_]*)*$",
        maxLength: 128,
      },
    },
  });
  const authzDecisionZod = z
    .object({
      decision: z.enum(["allow", "deny", "require_approval"]),
      reason_code: z
        .string()
        .max(128)
        .regex(/^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$/),
    })
    .strict();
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
  const listZodSchemas: Record<string, SafeParser> = {
    "organization-list": z
      .object({
        items: z.array(schemaRegistry["organization"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "principal-list": z
      .object({
        items: z.array(schemaRegistry["principal"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "credential-list": z
      .object({
        items: z.array(schemaRegistry["credential"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "space-list": z
      .object({
        items: z.array(schemaRegistry["space"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "space-policy-list": z
      .object({
        items: z.array(schemaRegistry["space-policy"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "organization-membership-list": z
      .object({
        items: z.array(schemaRegistry["organization-membership"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "space-membership-list": z
      .object({
        items: z.array(schemaRegistry["space-membership"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "role-list": z
      .object({
        items: z.array(schemaRegistry["role"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "permission-list": z
      .object({
        items: z.array(schemaRegistry["permission"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "principal-role-assignment-list": z
      .object({
        items: z.array(schemaRegistry["principal-role-assignment"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "delegation-grant-list": z
      .object({
        items: z.array(schemaRegistry["delegation-grant"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "resource-list": z
      .object({
        items: z.array(schemaRegistry["resource"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
    "audit-log-list": z
      .object({
        items: z.array(schemaRegistry["audit-log"]),
        next_cursor: z.string().nullable().optional(),
      })
      .strict(),
  };
  const zodSchemas: Record<string, SafeParser> = {
    ...schemaRegistry,
    ...listZodSchemas,
  };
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
    } else if (exchange.schema === "authz-decision-response") {
      ajvAccept = authzDecisionAjv(exchange.value) === true;
      zodAccept = authzDecisionZod.safeParse(exchange.value).success;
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
  if (coveredOperations.size !== EXPECTED_OPERATION_COUNT) {
    console.error(
      `LIVE_THREE_WAY_DIFFERENTIAL_FAILED exchanges=${String(exchanges.length)} operations=${String(coveredOperations.size)}/${String(EXPECTED_OPERATION_COUNT)} mismatches=0`,
    );
    process.exit(1);
  }
  console.log(
    `LIVE_THREE_WAY_DIFFERENTIAL_OK exchanges=${String(exchanges.length)} schemas=${String(schemaSet.size)} problems=${String(problemCount)} engines=3 accepted=${String(accepted)} operations=${String(coveredOperations.size)}/${String(EXPECTED_OPERATION_COUNT)} mismatches=0`,
  );
}

await main();
