import type { Model_Serialize as Model } from "@/desktop/bindings.gen";

// The model to get first when no other of its kind is here.
export function missingModel(
  models: Model[],
  kind: Model["kind"],
): Model | undefined {
  const ofKind = models.filter((model) => model.kind === kind);
  if (ofKind.some(({ state }) => state.kind === "installed")) return undefined;
  return ofKind.find((model) => model.recommended);
}
