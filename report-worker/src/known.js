// The earbud models QuickBuds knows (models.json). A public number shows a model only from this list: any other
// name can be a Bluetooth name the person chose.
import catalog from "../../app/src/main/assets/models.json" with { type: "json" };

export const MODELS = new Set([...catalog.whiteList, ...(catalog.soundcore ?? [])].map((m) => m.name.toLowerCase()));

/** The model as it may show in public: a known name, "" for none (a crash report), or "other earbuds". */
export function publicModel(name) {
  const s = String(name ?? "").trim();
  if (!s) return "";
  return MODELS.has(s.toLowerCase()) ? s : "other earbuds";
}
