// Regenerate the static Angular icon registry from the vendored Lucide icon
// data (tools/icon-source.json). The source is self-contained: the Angular app
// has no React or lucide runtime/build dependency. Lucide is ISC licensed.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const appRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const sourcePath = join(appRoot, "tools/icon-source.json");
const outFile = join(appRoot, "src/app/core/ui/icon-nodes.generated.ts");

const source = JSON.parse(readFileSync(sourcePath, "utf8"));
const nodes = source.icons;
const protocolMap = source.protocol;
if (!nodes || !protocolMap) {
  throw new Error("tools/icon-source.json must contain { icons, protocol }");
}

const header = `// AUTO-GENERATED from tools/icon-source.json (Lucide, ISC License).
// Do not edit by hand; regenerate with npm run icons:generate.
// Only icons referenced by the UI are included.
`;
const body =
  header +
  `\nexport type SvgNode = readonly [tag: string, attrs: Readonly<Record<string, string | number>>, children?: ReadonlyArray<SvgNode>];\n\n` +
  `export const ICON_NODES: Readonly<Record<string, readonly SvgNode[]>> = ${JSON.stringify(nodes, null, 2)} as const;\n\n` +
  `/** Protocol icon-name (kebab) -> Lucide icon key. */\n` +
  `export const PROTOCOL_ICON_MAP: Readonly<Record<string, string>> = ${JSON.stringify(protocolMap, null, 2)} as const;\n`;
writeFileSync(outFile, body, "utf8");
console.log(
  `icons=${Object.keys(nodes).length} protocol=${Object.keys(protocolMap).length} -> ${outFile}`,
);
