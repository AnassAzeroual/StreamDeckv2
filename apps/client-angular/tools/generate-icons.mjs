// Generate a static Lucide icon registry for the Angular app from the already
// installed lucide-react package (Lucide is ISC licensed). Only the icons
// referenced by the current UI are included; no React/lucide runtime dependency
// is needed in Angular.
import { readFileSync, writeFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const appRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repo = resolve(appRoot, "../..");
const reactSrc = join(repo, "apps/client/src");
const iconsDir = join(repo, "apps/client/node_modules/lucide-react/dist/esm/icons");
const outFile = join(appRoot, "src/app/core/ui/icon-nodes.generated.ts");

const kebab = (name) =>
  name
    .replace(/([a-z0-9])([A-Z])/g, "$1-$2")
    .replace(/([A-Z]+)([A-Z][a-z])/g, "$1-$2")
    .replace(/([a-zA-Z])(\d)/g, "$1-$2")
    .toLowerCase();

const files = [];
const walk = (dir) => {
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) walk(full);
    else if (/\.(tsx|ts)$/.test(entry) && !/\.spec\./.test(entry)) files.push(full);
  }
};
walk(reactSrc);

const direct = new Set();
for (const file of files) {
  if (file.endsWith("icons.tsx")) continue;
  const text = readFileSync(file, "utf8");
  for (const match of text.matchAll(/import\s*\{([^}]*)\}\s*from\s*["']lucide-react["']/g)) {
    for (const raw of match[1].split(",")) {
      const name = raw.trim().replace(/^type\s+/, "").split(/\s+as\s+/)[0].trim();
      if (name && /^[A-Z]/.test(name)) direct.add(name);
    }
  }
}

// Protocol icon vocabulary mapping from icons.tsx (key -> component name).
const iconsTsx = readFileSync(join(reactSrc, "icons.tsx"), "utf8");
const iconMapBlock = iconsTsx.match(/const ICONS:[\s\S]*?=\s*\{([\s\S]*?)\n\};/);
if (!iconMapBlock) throw new Error("could not parse ICONS map from icons.tsx");
const protocolMap = {};
const protocolComponents = new Set();
for (const line of iconMapBlock[1].split("\n")) {
  const pair = line.match(/^\s*["']?([\w-]+)["']?\s*:\s*([A-Za-z0-9_]+)\s*,?\s*$/);
  if (!pair) continue;
  protocolMap[pair[1]] = kebab(pair[2]);
  protocolComponents.add(pair[2]);
}

const allComponents = new Set([...direct, ...protocolComponents]);
const nodes = {};
const missing = [];
for (const component of [...allComponents].sort()) {
  const icon = kebab(component);
  let path = join(iconsDir, `${icon}.mjs`);
  try {
    let found = null;
    for (let hop = 0; hop < 6 && !found; hop += 1) {
      const source = readFileSync(path, "utf8");
      const alias = source.match(/export \{ default \} from '\.\/([^']+)\.mjs'/);
      if (alias) {
        path = join(iconsDir, `${alias[1]}.mjs`);
        continue;
      }
      const mod = await import(`file:///${path.replaceAll("\\", "/")}`);
      if (mod.__iconData) {
        found = mod.__iconData.node;
      } else {
        throw new Error("no __iconData in " + path);
      }
    }
    if (!found) throw new Error("alias chain too deep");
    nodes[icon] = found;
  } catch (error) {
    missing.push(`${component} -> ${icon}: ${error.message}`);
  }
}
if (missing.length) {
  console.error("MISSING ICONS:\n" + missing.join("\n"));
  process.exit(1);
}

const header = `// AUTO-GENERATED from lucide-react 1.94.0 icon data (Lucide, ISC License).
// Do not edit by hand; regenerate with target/generate-angular-icons.mjs.
// Only icons referenced by the UI are included.
`;
const body =
  header +
  `\nexport type SvgNode = readonly [tag: string, attrs: Readonly<Record<string, string | number>>, children?: ReadonlyArray<SvgNode>];\n\n` +
  `export const ICON_NODES: Readonly<Record<string, readonly SvgNode[]>> = ${JSON.stringify(nodes, null, 2)} as const;\n\n` +
  `/** Protocol icon-name (kebab) -> Lucide icon key. */\n` +
  `export const PROTOCOL_ICON_MAP: Readonly<Record<string, string>> = ${JSON.stringify(protocolMap, null, 2)} as const;\n`;
writeFileSync(outFile, body, "utf8");
console.log(`icons=${Object.keys(nodes).length} protocol=${Object.keys(protocolMap).length} -> ${outFile}`);
