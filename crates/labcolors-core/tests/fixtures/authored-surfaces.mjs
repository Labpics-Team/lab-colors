import { writeFileSync } from "node:fs";
import { colors } from "../../../../packages/colors/authoring.js";

const c = colors({ reference: { page: "#ffffff", rail: "#000000" } });
const page = c.surface("page");
const rail = c.surface("rail");
const panel = c.fixed("glass", "#202020").on(rail, { opacity: 0.5 });
const ink = c.role("lettering", "#666666", { domain: "neutral" });
const body = ink.on(page, { contrast: "wcag22-text" });
const label = ink.on(panel, { contrast: "wcag22-text",
  tone: { curve: [["#000000", "#f0f0f0"], ["#ffffff", "#202020"]] } });
c.separate(body, label, [0.05, 2]);
const { bytes } = c.encode({ panel, body, label, caption: label });
writeFileSync(new URL("authored-surfaces.lcpw", import.meta.url), bytes);
