import { useEffect, useState, type ReactNode } from "react";
import { RotateCcw, Sparkles } from "lucide-react";
import { useT } from "../i18n";
import { api, errorMessage, type ProfileDocuments, type ProfileRevision, type WatchPreferences } from "../lib/ipc";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";

function renderInline(text: string) {
  return text.split(/(\*\*[^*]+\*\*|\*[^*]+\*)/g).map((part, i) => {
    if (part.startsWith("**") && part.endsWith("**")) return <strong key={i}>{part.slice(2, -2)}</strong>;
    if (part.startsWith("*") && part.endsWith("*")) return <em key={i}>{part.slice(1, -1)}</em>;
    return part;
  });
}

function MarkdownDoc({ markdown }: { markdown: string }) {
  const blocks: ReactNode[] = [];
  let list: string[] = [];
  const flush = (key: number) => {
    if (list.length) {
      blocks.push(<ul className="md-list" key={`ul-${key}`}>{list.map((item, i) => <li key={i}>{renderInline(item)}</li>)}</ul>);
      list = [];
    }
  };
  markdown.split("\n").forEach((raw, idx) => {
    const line = raw.trimEnd();
    const trimmed = line.trim();
    if (!trimmed) { flush(idx); return; }
    if (trimmed.startsWith("### ")) { flush(idx); blocks.push(<h3 className="md-h3" key={idx}>{renderInline(trimmed.slice(4))}</h3>); return; }
    if (trimmed.startsWith("## ")) { flush(idx); blocks.push(<h2 className="md-h2" key={idx}>{renderInline(trimmed.slice(3))}</h2>); return; }
    if (trimmed.startsWith("# ")) { flush(idx); blocks.push(<h1 className="md-h1" key={idx}>{renderInline(trimmed.slice(2))}</h1>); return; }
    const bullet = trimmed.match(/^[-*•]\s+(.*)/);
    if (bullet) { list.push(bullet[1]); return; }
    flush(idx);
    blocks.push(<p className="md-p" key={idx}>{renderInline(trimmed)}</p>);
  });
  flush(-1);
  return <article className="profile-document md-doc">{blocks}</article>;
}

type SignalGroup = { title: string; terms: string[] };

function parseSignalGroups(markdown: string): SignalGroup[] {
  const groups: SignalGroup[] = [];
  let current: SignalGroup = { title: "", terms: [] };
  const push = () => { if (current.title || current.terms.length) groups.push(current); };
  for (const raw of markdown.split("\n")) {
    const line = raw.trim();
    if (!line) continue;
    if (line.startsWith("#")) {
      push();
      current = { title: line.replace(/^#+\s*/, ""), terms: [] };
      continue;
    }
    // Only bullet lines are terms — prose lines (intro paragraph) are skipped.
    const bullet = line.match(/^[-*•]\s+(.*)/);
    if (!bullet) continue;
    for (const term of bullet[1].split(/[,;•]/)) {
      const clean = term.trim().replace(/^[`"']+|[`"']+$/g, "");
      if (clean) current.terms.push(clean);
    }
  }
  push();
  return groups.filter((g) => g.terms.length > 0);
}

function KeywordSignalBoard({ markdown }: { markdown: string }) {
  const groups = parseSignalGroups(markdown);
  if (!groups.length) return <article className="profile-document profile-document--keywords">{markdown}</article>;
  return (
    <div className="signal-board">
      {groups.map((group, i) => (
        <section className="signal-group" key={i}>
          {group.title ? <h3 className="signal-group__title">{group.title}</h3> : null}
          <div className="signal-group__terms">
            {group.terms.map((term, j) => <span className="signal-chip" key={j}>{term}</span>)}
          </div>
        </section>
      ))}
    </div>
  );
}

export default function Profile({ onRedoProfile }: { onRedoProfile: () => Promise<void> }) {
  const { t } = useT();
  const [preferences, setPreferences] = useState<WatchPreferences | null>(null);
  const [documents, setDocuments] = useState<ProfileDocuments | null>(null);
  const [docsFailed, setDocsFailed] = useState(false);
  const [revisions, setRevisions] = useState<ProfileRevision[]>([]);
  const [aiAvailable, setAiAvailable] = useState(false);
  const [busy, setBusy] = useState<"restore" | "save" | "regen" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notesDraft, setNotesDraft] = useState("");
  const [keywordsDraft, setKeywordsDraft] = useState("");
  const [saved, setSaved] = useState(false);

  const refresh = async () => {
    const [nextPreferences, nextRevisions, status] = await Promise.all([
      api.getWatchPreferences(),
      api.profileRevisions(),
      api.ollamaStatus(),
    ]);
    setPreferences(nextPreferences);
    setNotesDraft(nextPreferences.notes ?? "");
    setKeywordsDraft(nextPreferences.keywords.join(", "));
    setRevisions(nextRevisions);
    setAiAvailable(Boolean(status.available));
    // Show the stored documents instantly; only call the model when asked.
    try {
      setDocuments(await api.readProfileDocuments());
      setDocsFailed(false);
    } catch {
      setDocsFailed(true);
      if (status.available) {
        try { setDocuments(await api.generateProfileDocuments()); setDocsFailed(false); }
        catch { /* stays in failed state until user retries */ }
      }
    }
  };

  useEffect(() => { void refresh().catch((e) => setError(errorMessage(e))); }, []);

  const saveNotesAndKeywords = async () => {
    if (!preferences) return;
    setBusy("save"); setError(null); setSaved(false);
    try {
      const keywords = Array.from(new Set(keywordsDraft.split(/[,;\n]/).map((term) => [...term.trim()].slice(0, 60).join("")).filter(Boolean))).slice(0, 20);
      const next = { ...preferences, notes: notesDraft.trim(), keywords };
      await api.saveWatchPreferences(next);
      setPreferences(next);
      setSaved(true);
      window.setTimeout(() => setSaved(false), 2000);
      try { const docs = await api.generateProfileDocuments(); setDocuments(docs); setDocsFailed(false); } catch { setDocsFailed(true); }
      setRevisions(await api.profileRevisions());
    } catch (reason) { setError(errorMessage(reason)); }
    finally { setBusy(null); }
  };

  const regenerate = async () => {
    setBusy("regen"); setError(null);
    try {
      const docs = await api.generateProfileDocuments();
      setDocuments(docs); setDocsFailed(false);
    } catch { setDocsFailed(true); }
    finally { setBusy(null); }
  };

  const exportPrefs = () => {
    if (!preferences) return;
    const blob = new Blob([JSON.stringify(preferences, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "watch_preferences.json";
    a.click();
    // Révocation différée : une révocation immédiate peut annuler le
    // téléchargement dans WebView2.
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  };

  const restore = async (id: number) => {
    setBusy("restore"); setError(null);
    try {
      const restored = await api.restoreProfileRevision(id);
      setPreferences(restored);
      // Les brouillons affichés doivent refléter la version restaurée.
      setNotesDraft(restored.notes ?? "");
      setKeywordsDraft(restored.keywords.join(", "));
      setSaved(false);
      setRevisions(await api.profileRevisions());
    } catch (reason) { setError(errorMessage(reason)); }
    finally { setBusy(null); }
  };

  return (
    <div className="page profile-page">
      <header className="profile-mast">
        <div>
          <p className="eyebrow">MON PROFIL</p>
          <h1 className="page-title">{t.profile.title}</h1>
          <p className="page-sub">{t.profile.subtitle}</p>
        </div>
        <Button variant="ghost" onClick={() => void onRedoProfile()}>{t.profile.redo}</Button>
      </header>
      {error ? <p className="form-error">{error}</p> : null}

      {preferences ? (
        <Card className="profile-inputs">
          <h2 className="section-title card-title">Tes notes et mots-clés</h2>
          <p className="field-hint">Texte libre, mots, expressions, phrases, sujets — écris ce que tu veux. Pas d'infos personnelles ni de hors-sujet : ça ne sera pas pris en compte. L'IA s'en sert pour rédiger ton profil et ta liste de signaux.</p>
          <label className="profile-field">
            <span>Texte libre</span>
            <textarea className="profile-prompt" value={notesDraft} maxLength={4000} rows={4} placeholder="Ex. je veux surtout de la recherche appliquée, pas de vendeurs de.cloud. J'aime les retours d'expérience concrets et les comparatifs." onChange={(event) => setNotesDraft(event.target.value)} />
          </label>
          <label className="profile-field">
            <span>Mots-clés prioritaires</span>
            <textarea className="profile-prompt" value={keywordsDraft} maxLength={500} rows={2} placeholder="Ex. Kubernetes, faille zero-day, benchmark LLM" onChange={(event) => setKeywordsDraft(event.target.value)} />
          </label>
          <div className="profile-proposal-actions">
            <Button disabled={busy !== null} onClick={() => void saveNotesAndKeywords()}>{busy === "save" ? "Enregistrement…" : "Enregistrer et régénérer le profil"}</Button>
            <Button variant="ghost" disabled={busy !== null || !aiAvailable} onClick={() => void regenerate()}><Sparkles size={15} />{busy === "regen" ? "Génération…" : "Régénérer avec l'IA"}</Button>
            <Button variant="ghost" disabled={!preferences} onClick={exportPrefs}>Exporter pour GitHub</Button>
            {saved ? <span className="note-ok">Enregistré</span> : null}
          </div>
        </Card>
      ) : null}

      <div className="profile-grid">
        <Card className="profile-summary">
          <h2 className="section-title card-title">Mon profil de veille</h2>
          {documents?.profile_markdown
            ? <MarkdownDoc markdown={documents.profile_markdown} />
            : <p className="profile-empty">{docsFailed ? "L'IA n'a pas encore réussi à rédiger le profil (modèle lent au premier appel). Réessaie dans un instant." : "Préparation de ton profil…"}</p>}
        </Card>

        <Card className="profile-keywords"><h2 className="section-title card-title">Mots-clés et signaux</h2><p className="field-hint">Termes anglais et français mélangés volontairement : la majorité des flux sont anglophones, le français couvre les sources FR. Ces termes alimentent le filtrage — équivalents d'une même idée regroupés.</p>{documents?.keywords_markdown ? <KeywordSignalBoard markdown={documents.keywords_markdown} /> : <p className="profile-empty">{docsFailed ? "La génération a échoué — réessaie via « Enregistrer et régénérer »." : "Préparation des mots-clés…"}</p>}</Card>
      </div>

      <Card className="profile-history">
        <div><h2 className="section-title card-title">{t.profile.history}</h2><p className="field-hint">{t.profile.historyHint}</p></div>
        {revisions.length === 0 ? <p className="profile-empty">{t.profile.emptyHistory}</p> : <div className="profile-revisions">{revisions.slice(0, 3).map((revision) => <div className="profile-revision" key={revision.id}><span>Modification du {new Date(revision.created_at).toLocaleString("fr-FR", { dateStyle: "medium", timeStyle: "short" })}</span><Button size="sm" variant="ghost" disabled={busy !== null} onClick={() => void restore(revision.id)}><RotateCcw size={14} />{t.profile.restore}</Button></div>)}</div>}
      </Card>
    </div>
  );
}
