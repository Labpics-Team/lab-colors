import { writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { authoringSurface, loadAuthoringDocuments } from "./authoring-surface.mjs";
const path = process.argv[2];
if (!path) throw new Error("usage: emit-authoring-surface.mjs OUTPUT");
const documents = await loadAuthoringDocuments(fileURLToPath(new URL("../packages/colors", import.meta.url)));
const operations = Object.fromEntries(Array.from(authoringSurface(documents),
  ([name, arities]) => [name, [...arities].sort((a, b) => a - b)]));
await writeFile(path, JSON.stringify({schemaVersion: 2, operations}));
