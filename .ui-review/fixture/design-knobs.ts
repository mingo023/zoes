// The FIXTURE_DESIGN_* knobs that refuse or delay an answer, over plain values. fixture.ts documents each.
type Env = Record<string, string | undefined>;

// pocketd's words for each code (internal/design/store.go and agent.go, internal/wsserver/design.go).
const SAID: Record<string, string> = {
  design_conflict: "The designs changed; refresh and try again",
  design_invalid: "That isn't a valid design request",
  design_not_found: "That design or folder doesn't exist anymore",
  design_too_large: "That page is over 512 KB",
  design_no_project: "That page's folder isn't in a project anymore",
  design_no_page: "That call rendered no page",
  design_forbidden: "That design isn't in this chat's project",
};
const BROKEN = "Something went wrong with that design; try again";

export const refusalOf = (env: Env, type: string): { code?: string; message: string } | undefined => {
  const coded = (code?: string) => (code ? { code, message: SAID[code] ?? BROKEN } : undefined);
  if (type === "design.list" && env.FIXTURE_DESIGN_LIST_FAIL) return { message: BROKEN };
  if (type === "design.import" && env.FIXTURE_DESIGN_IMPORT_FAIL) return { message: BROKEN };
  if (type === "design.save") return coded(env.FIXTURE_DESIGN_SAVE_REFUSE);
  if (type === "design.bind") return coded(env.FIXTURE_DESIGN_BIND_REFUSE);
  if (/^design\.(folder\.|move$)/.test(type) && env.FIXTURE_DESIGN_REFUSE) return coded("design_conflict");
};

export const delayOf = (env: Env, type: string): number => {
  const name = { "design.list": "LIST", "design.get": "GET", "design.save": "SAVE", "design.import": "IMPORT" }[type];
  return name ? Number(env[`FIXTURE_DESIGN_${name}_MS`] ?? 0) : 0;
};

/** `html` as another window would leave it. */
export const movedPage = (html: string) => {
  const moved = html.replace("Temples, tea houses", "Shrines, tea houses");
  return moved === html ? `${html}\n<!-- saved in another window -->` : moved;
};
