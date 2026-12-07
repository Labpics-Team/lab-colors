import { createColors } from "@labpics/colors";

const ui = await createColors({
  surfaces: { canvas: "#f5f3ed" },
  palette: { accent: "#0067f4", ink: "#ffffff" },
  tokens: {
    action: { color: "accent", on: "canvas" },
    actionLabel: { color: "ink", on: "action", as: "text" },
    link: { color: "accent", on: "canvas", as: "text" },
  },
});

const element = document.querySelector<HTMLElement>(".app");
if (!element) throw new Error("Missing .app");
const view = ui.attach(element);
view.update({ surfaces: { canvas: "#44515f" } });
