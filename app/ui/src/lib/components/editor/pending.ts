// Edits typed but not yet handed to the engine: the URL bar commits on blur, the body after a pause.
// Send and save first commit them, so the engine works on what is on screen.

type Commit = () => Promise<unknown> | unknown;

const commits = new Set<Commit>();

/** Registers `commit`, which sends this editor's held edits and resolves once the engine has them. */
export function holdEdits(commit: Commit): () => void {
  commits.add(commit);
  return () => commits.delete(commit);
}

/** Sends every held edit and waits until the engine has applied them. */
export async function commitEdits(): Promise<void> {
  await Promise.all([...commits].map((commit) => commit()));
}
