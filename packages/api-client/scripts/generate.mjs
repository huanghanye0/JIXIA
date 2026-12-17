import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import openapiTS, { astToString } from "openapi-typescript";

const here = dirname(fileURLToPath(import.meta.url));
const packageDir = resolve(here, "..");
const repoRoot = resolve(packageDir, "..", "..");
const generatedDir = join(packageDir, "src", "generated");
const schemaDir = join(repoRoot, "contracts", "schemas", "v1");
const openapiFile = join(repoRoot, "contracts", "openapi", "v1", "core-api.yaml");

mkdirSync(generatedDir, { recursive: true });

const ast = await openapiTS(pathToFileURL(openapiFile));
const openapiTypes = astToString(ast);
writeFileSync(join(generatedDir, "openapi.d.ts"), openapiTypes, "utf8");

function varName(schemaName) {
  const camel = schemaName.replace(/-([a-z0-9])/g, (_, char) => char.toUpperCase());
  return `${camel}Schema`;
}

function refName(ref) {
  const last = ref.split("/").pop() ?? ref;
  return last.replace(/\.schema\.json$/, "");
}

function genString(schema) {
  if (schema.enum !== undefined) {
    return `z.enum(${JSON.stringify(schema.enum)} as const)`;
  }
  if (schema.const !== undefined) {
    return `z.literal(${JSON.stringify(schema.const)})`;
  }
  let expr = "z.string()";
  if (schema.minLength !== undefined) {
    expr += `.min(${schema.minLength})`;
  }
  if (schema.maxLength !== undefined) {
    expr += `.max(${schema.maxLength})`;
  }
  if (schema.pattern !== undefined) {
    expr += `.regex(new RegExp(${JSON.stringify(schema.pattern)}))`;
  }
  return expr;
}

function genConstraint(prop, constraint, baseExpr) {
  const access = `${baseExpr}[${JSON.stringify(prop)}]`;
  if (constraint.const !== undefined) {
    return `${access} === ${JSON.stringify(constraint.const)}`;
  }
  if (constraint.pattern !== undefined) {
    return `(typeof ${access} === "string" && new RegExp(${JSON.stringify(constraint.pattern)}).test(${access}))`;
  }
  if (constraint.type === "null") {
    return `(${access} === null || ${access} === undefined)`;
  }
  if (constraint.$ref !== undefined) {
    const target = varName(refName(constraint.$ref));
    return `${target}.safeParse(${access}).success`;
  }
  if (constraint.enum !== undefined) {
    const values = JSON.stringify(constraint.enum);
    return `${values}.includes(${access} as never)`;
  }
  throw new Error(`unsupported conditional constraint: ${JSON.stringify(constraint)}`);
}

function genCondition(ifSchema, baseExpr) {
  const properties = ifSchema.properties ?? {};
  const checks = [];
  for (const [prop, constraint] of Object.entries(properties)) {
    checks.push(genConstraint(prop, constraint, baseExpr));
  }
  if (checks.length === 0) {
    throw new Error("unsupported conditional without properties");
  }
  return checks.join(" && ");
}

function genConditionalRules(schema, baseExpr) {
  const allOf = schema.allOf;
  if (!Array.isArray(allOf) || allOf.length === 0) {
    return "";
  }
  const lines = [];
  for (const rule of allOf) {
    const ifSchema = rule.if;
    const thenSchema = rule.then;
    if (ifSchema === undefined || thenSchema === undefined) {
      throw new Error("allOf entries must be if/then rules");
    }
    const condition = genCondition(ifSchema, baseExpr);
    const checks = [];
    for (const required of thenSchema.required ?? []) {
      checks.push(`${baseExpr}[${JSON.stringify(required)}] !== undefined`);
    }
    for (const [prop, constraint] of Object.entries(thenSchema.properties ?? {})) {
      checks.push(genConstraint(prop, constraint, baseExpr));
    }
    const checkExpression = checks.length === 0 ? "true" : checks.join(" && ");
    lines.push(`  if (${condition}) {`);
    lines.push(`    if (!(${checkExpression})) {`);
    lines.push(
      `      ctx.addIssue({ code: z.ZodIssueCode.custom, message: ${JSON.stringify(`conditional rule failed for ${schema.$id ?? "schema"}`)} });`,
    );
    lines.push("    }");
    lines.push("  }");
  }
  return `.superRefine((value, ctx) => {\n${lines.join("\n")}\n})`;
}

function genObject(schema) {
  const properties = schema.properties ?? {};
  const required = schema.required ?? [];
  const entries = Object.entries(properties).map(([key, value]) => {
    const generated = gen(value);
    const property = required.includes(key) ? generated : `${generated}.optional()`;
    return `${JSON.stringify(key)}: ${property}`;
  });
  let expr = `z.object({ ${entries.join(", ")} }).strict()`;
  for (const field of required) {
    expr += `.refine((value) => value[${JSON.stringify(field)}] !== undefined, { message: ${JSON.stringify(`missing required field ${field}`)} })`;
  }
  expr = `(${expr}${genConditionalRules(schema, "value")})`;
  return expr;
}

function gen(schema) {
  if (schema.$ref !== undefined) {
    return `z.lazy(() => ${varName(refName(schema.$ref))})`;
  }
  if (schema.anyOf !== undefined) {
    return `z.union([${schema.anyOf.map(gen).join(", ")}])`;
  }
  if (schema.oneOf !== undefined) {
    return `z.union([${schema.oneOf.map(gen).join(", ")}])`;
  }
  if (schema.const !== undefined) {
    return `z.literal(${JSON.stringify(schema.const)})`;
  }
  if (schema.enum !== undefined) {
    return `z.enum(${JSON.stringify(schema.enum)} as const)`;
  }
  const type = schema.type;
  if (type === "string") {
    return genString(schema);
  }
  if (type === "integer") {
    let expr = "z.number().int()";
    if (schema.minimum !== undefined) {
      expr += `.min(${schema.minimum})`;
    }
    if (schema.maximum !== undefined) {
      expr += `.max(${schema.maximum})`;
    }
    return expr;
  }
  if (type === "boolean") {
    return "z.boolean()";
  }
  if (type === "null") {
    return "z.null()";
  }
  if (type === "array") {
    let expr = `z.array(${gen(schema.items)})`;
    if (schema.minItems !== undefined) {
      expr += `.min(${schema.minItems})`;
    }
    return expr;
  }
  if (type === "object") {
    return genObject(schema);
  }
  throw new Error(`unsupported schema node: ${JSON.stringify(schema)}`);
}

const schemaFiles = readdirSync(schemaDir)
  .filter((name) => name.endsWith(".schema.json"))
  .sort();
const schemas = new Map();
for (const filename of schemaFiles) {
  const name = filename.replace(/\.schema\.json$/, "");
  const document = JSON.parse(readFileSync(join(schemaDir, filename), "utf8"));
  schemas.set(name, document);
}

const lines = [];
lines.push("// Generated by packages/api-client/scripts/generate.mjs. Do not edit.");
lines.push('import { z } from "zod";');
lines.push(
  'import { runtimeUtcTimestampSchema as runtimeUtcTimestampSchemaBase } from "../runtime";',
);
lines.push("");
for (const [name, document] of schemas) {
  if (name === "utc-timestamp") {
    lines.push(
      "export const utcTimestampSchema = runtimeUtcTimestampSchemaBase;",
    );
    continue;
  }
  lines.push(`export const ${varName(name)} = ${gen(document)};`);
  lines.push("");
}
lines.push("export const schemaRegistry = {");
for (const name of schemas.keys()) {
  lines.push(`  ${JSON.stringify(name)}: ${varName(name)},`);
}
lines.push("} as const;");
lines.push("");

writeFileSync(join(generatedDir, "schemas.ts"), lines.join("\n"), "utf8");
console.log(
  `generated openapi.d.ts and schemas.ts for ${schemas.size} contract schemas`,
);
