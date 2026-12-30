import { writeFileSync } from "node:fs";
import { colors } from "../../../../packages/colors/authoring.js";

for (const variant of ["adaptive", "fixed", "varying-output"]) {
  const c = colors();
  const matte = c.surface("matte");
  const outgoing = c.fixed("placeholder", "#f1f5f9").on(matte, {opacity: c.opacity("outgoing", 1)});
  const incoming = c.fixed("photo", "#fff7ed").on(outgoing, {opacity: c.opacity("incoming", 0)});
  const ink = variant === "fixed" ? c.fixed("outline", "#8dbbce")
    : c.role("outline", "#8dbbce", {prefer: "hue-and-chroma", identity: {maxHueDeviation: 6, chroma: [0.045, 0.07]}});
  const stroke = ink.on(incoming, {separation: [0.09, 2]});
  const graph = c.encode(variant === "varying-output" ? {stroke, imagePaint: incoming} : {stroke});
  writeFileSync(new URL("material-coordinate-" + variant + ".lcpw", import.meta.url), graph.bytes);
}
