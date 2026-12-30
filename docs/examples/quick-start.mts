import { createColors } from "@labpics/colors";

const ui = await createColors({
  surfaces: { canvas: "#f5f3ed" },
  palette: { accent: { color: "#0067f4", input: true }, ink: "#ffffff" },
  tokens: {
    action: { color: "accent", on: "canvas", as: "surface" },
    actionLabel: { color: "ink", on: "action", as: "text" },
    link: { color: "accent", on: "canvas", as: "text" },
  },
});

const element = document.querySelector<HTMLElement>(".app");
if (!element) throw new Error("Missing .app");
const view = await ui.attach(element);
await view.update({ surfaces: { canvas: "#44515f" } });
