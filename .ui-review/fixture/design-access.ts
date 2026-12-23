// Who may bind a design, as pocketd decides it (internal/wsserver/design_agent.go, then inProject in internal/design/agent.go).
type Design = { projectId: string | null; originHostId: string };
type Refusal = { code: string; message: string };

/** The id of the project whose folder, or `<folder>.worktrees`, holds `cwd`. */
export const projectAt = (cwd: string, projects: Iterable<[path: string, id: string]>): string | undefined => {
  for (const [path, id] of projects) if ([path, `${path}.worktrees`].some((p) => cwd === p || cwd.startsWith(`${p}/`))) return id;
};

export const bindRefusal = (design: Design | undefined, project: string | undefined, host: string): Refusal | undefined => {
  if (!project) return { code: "design_no_project", message: "That page's folder isn't in a project anymore" };
  if (!design) return { code: "design_not_found", message: "That design or folder doesn't exist anymore" };
  if (design.projectId !== project || design.originHostId !== host) return { code: "design_forbidden", message: "That design isn't in this chat's project" };
};
