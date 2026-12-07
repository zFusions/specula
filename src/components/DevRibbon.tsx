/** Visible uniquement en `tauri dev` (Vite). Absent du binaire release. */
export function DevRibbon() {
  if (!import.meta.env.DEV) return null;
  return (
    <section className="dev-live" aria-label="Mode développement">
      Live · Vite
    </section>
  );
}