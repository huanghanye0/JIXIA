import { spawnSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import Ajv2020 from "ajv/dist/2020.js";
import addFormats from "ajv-formats";
import { schemaRegistry } from "../src/generated/schemas";

interface FixtureCase {
  id: string;
  schema: string;
  description: string;
  value: unknown;
  expected: "accept" | "reject";
}

interface RustVerdict {
  id: string;
  schema: string;
  description: string;
  accept: boolean;
}

interface SafeParser {
  safeParse(input: unknown): { success: boolean };
}

const here = dirname(fileURLToPath(import.meta.url));
const packageDir = resolve(here, "..");
const repoRoot = resolve(packageDir, "..", "..");
const fixtureFile = join(
  repoRoot,
  "contracts",
  "fixtures",
  "boundary",
  "cases.jsonl",
);
const schemaDir = join(repoRoot, "contracts", "schemas", "v1");

const cases: FixtureCase[] = readFileSync(fixtureFile, "utf8")
  .split(/\r?\n/)
  .filter((line) => line.trim().length > 0)
  .map((line) => JSON.parse(line) as FixtureCase);

if (cases.length < 500) {
  throw new Error(`boundary corpus too small: ${cases.length} cases`);
}

const ajv = new Ajv2020({
  allErrors: true,
  strict: true,
  allowUnionTypes: true,
});
addFormats(ajv);
const schemaFiles = readdirSync(schemaDir)
  .filter((name) => name.endsWith(".schema.json"))
  .sort();
for (const filename of schemaFiles) {
  const text = readFileSync(join(schemaDir, filename), "utf8");
  const document = JSON.parse(text) as Record<string, unknown>;
  ajv.addSchema(document);
}

const rustRun = spawnSync(
  "cargo",
  [
    "run",
    "--quiet",
    "--manifest-path",
    join(repoRoot, "crates", "contracts", "Cargo.toml"),
    "--example",
    "fixture_verdicts",
  ],
  {
    cwd: repoRoot,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  },
);
if (rustRun.error !== undefined) {
  throw new Error(`failed to run rust verdict example: ${rustRun.error.message}`);
}
if (rustRun.status !== 0) {
  throw new Error(
    `rust verdict example failed with status ${String(rustRun.status)}: ${rustRun.stderr}`,
  );
}

const rustVerdicts = new Map<string, RustVerdict>();
for (const line of rustRun.stdout.split(/\r?\n/)) {
  if (!line.startsWith("RUST_VERDICT ")) {
    continue;
  }
  const verdict = JSON.parse(line.slice("RUST_VERDICT ".length)) as RustVerdict;
  rustVerdicts.set(verdict.id, verdict);
}

const zodSchemas: Record<string, SafeParser> = schemaRegistry;

const failures: string[] = [];
let rustAccepted = 0;
let ajvAccepted = 0;
let zodAccepted = 0;
const schemaSet = new Set<string>();

for (const testCase of cases) {
  schemaSet.add(testCase.schema);
  const rustVerdict = rustVerdicts.get(testCase.id);
  if (rustVerdict === undefined) {
    failures.push(`${testCase.id}: missing rust verdict`);
    continue;
  }
  const ajvValidator = ajv.getSchema(
    `https://schemas.jixia.dev/v1/${testCase.schema}.schema.json`,
  );
  if (ajvValidator === undefined) {
    failures.push(`${testCase.id}: missing ajv schema for ${testCase.schema}`);
    continue;
  }
  const zodSchema = zodSchemas[testCase.schema];
  if (zodSchema === undefined) {
    failures.push(`${testCase.id}: missing zod schema for ${testCase.schema}`);
    continue;
  }
  const rustAccept = rustVerdict.accept;
  const ajvAccept = ajvValidator(testCase.value);
  const zodAccept = zodSchema.safeParse(testCase.value).success;
  if (rustAccept) {
    rustAccepted += 1;
  }
  if (ajvAccept) {
    ajvAccepted += 1;
  }
  if (zodAccept) {
    zodAccepted += 1;
  }
  const expected = testCase.expected === "accept";
  if (
    rustAccept !== ajvAccept ||
    rustAccept !== zodAccept ||
    ajvAccept !== zodAccept ||
    rustAccept !== expected
  ) {
    failures.push(
      `${testCase.id} [${testCase.schema}] ${testCase.description}: expected=${String(expected)} rust=${String(rustAccept)} ajv=${String(ajvAccept)} zod=${String(zodAccept)}`,
    );
  }
}

if (failures.length > 0) {
  console.error(
    `THREE_WAY_DIFFERENTIAL_FAILED cases=${cases.length} mismatches=${failures.length}`,
  );
  for (const failure of failures.slice(0, 50)) {
    console.error(failure);
  }
  process.exit(1);
}

console.log(
  `THREE_WAY_DIFFERENTIAL_OK cases=${cases.length} schemas=${schemaSet.size} engines=3 rust_accept=${rustAccepted} ajv_accept=${ajvAccepted} zod_accept=${zodAccepted} mismatches=0`,
);
