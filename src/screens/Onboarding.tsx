import { useEffect, useMemo, useState } from "react";
import { ArrowLeft, ArrowRight, Check, Cpu, Heart, Radio, Rss, Shield, X } from "lucide-react";
import { useT } from "../i18n";
import { api, type InterestAnswer, type WatchPreferences } from "../lib/ipc";
import { INTEREST_QUESTIONS } from "../lib/interestQuestions";

function deriveActiveThemeIds(ratings: Record<string, number>): string[] {
  const best = new Map<string, number>();
  for (const item of INTEREST_QUESTIONS) {
    const rating = ratings[item.question_id] ?? 0;
    best.set(item.theme_id, Math.max(best.get(item.theme_id) ?? 0, rating));
  }
  return [...best.entries()]
    .filter(([, rating]) => rating >= 2)
    .map(([themeId]) => themeId)
    .sort();
}
import { AmbientBackdrop } from "../components/AmbientBackdrop";
import { BrandLogo } from "../components/BrandLogo";
import { Button } from "../components/ui/Button";
import { Spinner } from "../components/ui/Spinner";

type Phase = "intro" | "questions" | "priorities" | "keywords" | "personalizing" | "ready";
type Props = { onComplete: () => void; onCancel?: () => void; editing?: boolean };

const DEFAULT_PREFERENCES: WatchPreferences = {
  focus_types: [],
  keywords: [],
  excluded_keywords: [],
  volume: "balanced",
  notes: "",
};

function parseTerms(value: string) {
  return Array.from(new Set(
    value.split(/[,;\n]/)
      .map((term) => [...term.trim()].slice(0, 60).join(""))
      .filter(Boolean),
  )).slice(0, 20);
}

const CATEGORY_ICONS = { ai: Cpu, cybersecurity: Shield, development: Radio, open_source: Heart };

export default function Onboarding({ onComplete, onCancel, editing = false }: Props) {
  const { t } = useT();
  const [phase, setPhase] = useState<Phase>("intro");
  const [index, setIndex] = useState(0);
  const [ratings, setRatings] = useState<Record<string, number>>({});
  const [preferences, setPreferences] = useState<WatchPreferences>(DEFAULT_PREFERENCES);
  const [keywordsText, setKeywordsText] = useState("");
  const [excludedText, setExcludedText] = useState("");
  const [notesText, setNotesText] = useState("");
  const [stage, setStage] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    Promise.all([
      api.listInterestAnswers(),
      api.getWatchPreferences().catch(() => DEFAULT_PREFERENCES),
    ]).then(([saved, savedPreferences]) => {
      setRatings(Object.fromEntries(saved.map((answer) => [answer.question_id, answer.rating])));
      setPreferences(savedPreferences);
      setKeywordsText(savedPreferences.keywords.join(", "));
      setExcludedText(savedPreferences.excluded_keywords.join(", "));
      setNotesText(savedPreferences.notes ?? "");
    }).catch(() => setError(t.onboarding.loadError));
  }, [t.onboarding.loadError]);

  const question = INTEREST_QUESTIONS[index];
  const currentRating = question ? ratings[question.question_id] : undefined;
  const answeredCount = useMemo(() => INTEREST_QUESTIONS.filter((item) => ratings[item.question_id] !== undefined).length, [ratings]);
  const CategoryIcon = question ? CATEGORY_ICONS[question.theme_id as keyof typeof CATEGORY_ICONS] ?? Rss : Rss;

  const start = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.importCatalog();
      setPhase("questions");
    } catch {
      setError(t.onboarding.saveError);
    } finally {
      setBusy(false);
    }
  };

  const submit = async (
    finalRatings: Record<string, number>,
    finalPreferences: WatchPreferences,
    finalKeywords: string,
    finalExcluded: string,
    finalNotes: string,
  ) => {
    setError(null);
    setPhase("personalizing");
    try {
      for (let currentStage = 0; currentStage < t.onboarding.personalizingStages.length; currentStage += 1) {
        setStage(currentStage);
        await new Promise((resolve) => window.setTimeout(resolve, 620));
      }
      const answers: InterestAnswer[] = INTEREST_QUESTIONS.map((item) => ({
        question_id: item.question_id,
        theme_id: item.theme_id,
        keywords: item.keywords,
        rating: finalRatings[item.question_id] ?? 0,
      }));
      await api.saveProfile(answers, {
        focus_types: finalPreferences.focus_types,
        keywords: parseTerms(finalKeywords),
        excluded_keywords: parseTerms(finalExcluded),
        volume: finalPreferences.volume,
        notes: finalNotes.trim(),
        // Toujours recalculé depuis les réponses (premier onboarding comme
        // édition) : sinon modifier ses réponses ne changerait pas les thèmes.
        active_theme_ids: deriveActiveThemeIds(finalRatings),
      });
      // Profile is saved at this point — document generation is best-effort
      // and can be retried from the Profile screen if the model is slow.
      try { await api.generateProfileDocuments(); } catch { /* retried later */ }
      setPhase("ready");
    } catch {
      setPhase("questions");
      setError(t.onboarding.saveError);
    }
  };

  const finish = async () => {
    if (answeredCount !== INTEREST_QUESTIONS.length) return;
    await submit(ratings, preferences, keywordsText, excludedText, notesText);
  };

  // Dev/test shortcut: fills every field with a realistic tech profile and
  // runs the full AI generation path immediately.
  const runTestProfile = async () => {
    const testRatings: Record<string, number> = {
      "ai-agents": 3, "ai-performance": 2, "ai-research": 1,
      "cyber-cve": 3, "cyber-incidents": 2, "cyber-research": 2, privacy: 2,
      "language-ecosystem": 2, "frameworks-libraries": 2, "open-source-projects": 2,
      "engineering-practice": 2, "industry-products": 0,
      "cloud-platforms": 1, "hardware-chips": 1, "web-platform": 1, "infra-outages": 1,
    };
    const testPreferences: WatchPreferences = {
      focus_types: ["incidents", "releases"],
      keywords: [],
      excluded_keywords: [],
      volume: "balanced",
      notes: "",
    };
    const testKeywords = "agent IA autonome, tool use, CVE-2024, zero-day, faille critique, kubernetes, open source security, benchmark LLM";
    const testExcluded = "crypto, NFT, jeu vidéo, marketing, recap";
    const testNotes = "Je suis passionné par les agents IA autonomes et les failles de sécurité critiques. Je veux des articles techniques et actionnables, pas de la vulgarisation. Les benchmarks et sorties de modèles open source m'intéressent. Je ne veux pas de crypto, de gaming ou d'articles marketing.";
    setRatings(testRatings);
    setPreferences(testPreferences);
    setKeywordsText(testKeywords);
    setExcludedText(testExcluded);
    setNotesText(testNotes);
    await submit(testRatings, testPreferences, testKeywords, testExcluded, testNotes);
  };

  const next = () => {
    if (currentRating === undefined) return;
    if (index === INTEREST_QUESTIONS.length - 1) setPhase("priorities");
    else setIndex((value) => Math.min(value + 1, INTEREST_QUESTIONS.length - 1));
  };

  const toggleFocus = (focus: string) => {
    setPreferences((current) => ({
      ...current,
      focus_types: current.focus_types.includes(focus)
        ? current.focus_types.filter((item) => item !== focus)
        : current.focus_types.length < 3 ? [...current.focus_types, focus] : current.focus_types,
    }));
  };

  return (
    <main className="app app--boot app--plain onboarding-app">
      <AmbientBackdrop />
      <div className="onboarding-wrap">
        <section className={`onboarding-frame onboarding-frame--${phase}${editing ? " onboarding-frame--editing" : ""}`}>
          <header className="onboarding-topbar">
            <div className="onboarding-brand"><BrandLogo size={38} /><span>{t.appName}</span></div>
            {onCancel && phase !== "personalizing" && phase !== "ready" ? (
              <Button variant="ghost" size="sm" onClick={onCancel}><X size={15} /> {t.onboarding.close}</Button>
            ) : null}
          </header>

          {phase === "intro" ? (
            <div className="onboarding-intro onboarding-enter" key="intro">
              <div className="onboarding-intro__layout">
                <div className="onboarding-intro__copy">
                  <p className="kicker">{t.onboarding.introNote}</p>
                  <h1 className="onboarding-title">{t.onboarding.introTitle}</h1>
                  <p className="onboarding-copy">{t.onboarding.introBody}</p>
                  <p className="onboarding-promise"><Check size={16} /><span>{t.onboarding.editing}</span></p>
                  {error ? <p className="onboarding-error" role="alert">{error}</p> : null}
                  <Button variant="primary" className="onboarding-cta" disabled={busy} onClick={() => void start()}>
                    {busy ? <Spinner /> : <>{t.onboarding.beginProfile}<ArrowRight size={17} /></>}
                  </Button>
                  {import.meta.env.DEV ? (
                    <Button variant="ghost" size="sm" disabled={busy} onClick={() => void runTestProfile()}>
                      {t.onboarding.testFill}
                    </Button>
                  ) : null}
                </div>
                <aside className="onboarding-intro__topics" aria-label={t.onboarding.topicListLabel}>
                  <p className="kicker">{t.onboarding.topicListLabel}</p>
                  {t.onboarding.topicGroups.map((group) => (
                    <div className="onboarding-topic" key={group.title}>
                      <span className="onboarding-topic__rule" />
                      <div><h2>{group.title}</h2><p>{group.examples}</p></div>
                    </div>
                  ))}
                </aside>
              </div>
            </div>
          ) : null}

          {phase === "questions" && question ? (
            <div className="onboarding-quiz">
              <div className="onboarding-progress-meta">
                <span>{t.onboarding.progress} <b>{String(index + 1).padStart(2, "0")}</b> {t.onboarding.progressOf} {INTEREST_QUESTIONS.length}</span>
              </div>
              <div className="onboarding-progress-track"><span style={{ transform: `scaleX(${(index + 1) / INTEREST_QUESTIONS.length})` }} /></div>
              <div className="onboarding-question" key={question.question_id}>
                <div className="onboarding-question__eyebrow"><span className="onboarding-question__icon"><CategoryIcon size={17} /></span>{t.onboarding.categories[question.area]}</div>
                <h1 className="onboarding-question__title">{t.onboarding.questions[index]}</h1>
                <p className="onboarding-question__hint">{t.onboarding.questionHint}</p>
                <div className="interest-options" role="radiogroup" aria-label={t.onboarding.questions[index]}>
                  {t.onboarding.levels.map((label, rating) => (
                    <button key={label} className={`interest-option ${currentRating === rating ? "is-selected" : ""}`} type="button" role="radio" aria-checked={currentRating === rating}
                      onClick={() => setRatings((current) => ({ ...current, [question.question_id]: rating }))}>
                      <span className="interest-option__mark">{rating === 3 ? <Heart size={17} fill="currentColor" /> : rating === 2 ? <Check size={17} /> : rating === 1 ? <span className="interest-option__dash" /> : <X size={16} />}</span>
                      <span>{label}</span>
                    </button>
                  ))}
                </div>
              </div>
              {error ? <p className="onboarding-error" role="alert">{error}</p> : null}
              <footer className="onboarding-question-footer">
                <Button variant="ghost" onClick={() => index === 0 ? setPhase("intro") : setIndex((value) => value - 1)}><ArrowLeft size={16} /> {t.onboarding.back}</Button>
                <Button variant="primary" disabled={currentRating === undefined || busy} onClick={next}>
                  {index === INTEREST_QUESTIONS.length - 1 ? t.onboarding.complete : t.onboarding.continue}<ArrowRight size={16} />
                </Button>
              </footer>
            </div>
          ) : null}

          {phase === "priorities" ? (
            <div className="onboarding-profile-step onboarding-enter" key="priorities">
              <div className="onboarding-profile-progress">
                <span>{t.onboarding.profileProgress}</span>
                <strong>{t.onboarding.profileStepOne}</strong>
              </div>
              <div className="onboarding-progress-track"><span style={{ transform: "scaleX(.5)" }} /></div>
              <div className="onboarding-profile-step__body">
                <h1 className="onboarding-question__title">{t.onboarding.focusTitle}</h1>
                <p className="onboarding-question__hint">{t.onboarding.focusHint}</p>
                <div className="profile-focus-grid">
                  {t.onboarding.focusOptions.map((option) => {
                    const selected = preferences.focus_types.includes(option.id);
                    return (
                      <button key={option.id} type="button" className={`profile-choice ${selected ? "is-selected" : ""}`} aria-pressed={selected} onClick={() => toggleFocus(option.id)}>
                        <span className="profile-choice__check">{selected ? <Check size={15} /> : null}</span>
                        <span><strong>{option.title}</strong><small>{option.detail}</small></span>
                      </button>
                    );
                  })}
                </div>
                <div className="profile-volume">
                  <h2>{t.onboarding.volumeTitle}</h2>
                  <div className="profile-volume__options">
                    {t.onboarding.volumeOptions.map((option) => (
                      <button key={option.id} type="button" className={`profile-volume__option ${preferences.volume === option.id ? "is-selected" : ""}`} aria-pressed={preferences.volume === option.id} onClick={() => setPreferences((current) => ({ ...current, volume: option.id as WatchPreferences["volume"] }))}>
                        <strong>{option.title}</strong><small>{option.detail}</small>
                      </button>
                    ))}
                  </div>
                </div>
              </div>
              <footer className="onboarding-question-footer">
                <Button variant="ghost" onClick={() => { setPhase("questions"); setIndex(INTEREST_QUESTIONS.length - 1); }}><ArrowLeft size={16} /> {t.onboarding.back}</Button>
                <Button variant="primary" onClick={() => setPhase("keywords")}>{t.onboarding.continue}<ArrowRight size={16} /></Button>
              </footer>
            </div>
          ) : null}

          {phase === "keywords" ? (
            <div className="onboarding-profile-step onboarding-enter" key="keywords">
              <div className="onboarding-profile-progress">
                <span>{t.onboarding.profileProgress}</span>
                <strong>{t.onboarding.profileStepTwo}</strong>
              </div>
              <div className="onboarding-progress-track"><span style={{ transform: "scaleX(1)" }} /></div>
              <div className="onboarding-profile-step__body onboarding-keywords-step">
                <h1 className="onboarding-question__title">{t.onboarding.keywordsTitle}</h1>
                <p className="onboarding-question__hint">{t.onboarding.keywordsHint}</p>
                <label className="profile-field">
                  <span>{t.onboarding.keywordsLabel}</span>
                  <textarea value={keywordsText} maxLength={500} onChange={(event) => setKeywordsText(event.target.value)} placeholder={t.onboarding.keywordsPlaceholder} rows={2} />
                </label>
                <label className="profile-field">
                  <span>{t.onboarding.notesLabel}</span>
                  <textarea value={notesText} maxLength={4000} onChange={(event) => setNotesText(event.target.value)} placeholder={t.onboarding.notesPlaceholder} rows={4} />
                </label>
                <p className="profile-privacy-note">{t.onboarding.keywordsPrivacy}</p>
                <label className="profile-field">
                  <span>{t.onboarding.excludedLabel}</span>
                  <textarea value={excludedText} maxLength={500} onChange={(event) => setExcludedText(event.target.value)} placeholder={t.onboarding.excludedPlaceholder} rows={2} />
                </label>
                <p className="profile-privacy-note">{t.onboarding.keywordsPrivacy}</p>
              </div>
              {error ? <p className="onboarding-error" role="alert">{error}</p> : null}
              <footer className="onboarding-question-footer">
                <Button variant="ghost" onClick={() => setPhase("priorities")}><ArrowLeft size={16} /> {t.onboarding.back}</Button>
                <Button variant="primary" disabled={busy} onClick={() => void finish()}>{busy ? <Spinner /> : <>{t.onboarding.finishProfile}<ArrowRight size={16} /></>}</Button>
              </footer>
            </div>
          ) : null}

          {phase === "personalizing" ? (
            <div className="onboarding-processing onboarding-enter" key="processing" aria-live="polite">
              <div className="processing-mark"><Spinner /></div>
              <h1 className="onboarding-title">{t.onboarding.personalizingTitle}</h1>
              <div className="processing-stages">
                {t.onboarding.personalizingStages.map((label, item) => (
                  <div className={`processing-stage ${item < stage ? "is-complete" : item === stage ? "is-current" : ""}`} key={label}>
                    <span className="processing-stage__icon">{item < stage ? <Check size={15} /> : item === stage ? <Spinner /> : <span />}</span>{label}
                  </div>
                ))}
              </div>
            </div>
          ) : null}

          {phase === "ready" ? (
            <div className="onboarding-ready onboarding-enter" key="ready">
              <span className="onboarding-ready__check"><Check size={27} /></span>
              <h1 className="onboarding-title">{t.onboarding.readyTitle}</h1>
              <p className="onboarding-copy">{t.onboarding.readyBody}</p>
              <Button variant="primary" className="onboarding-cta" onClick={onComplete}>{t.onboarding.enterApp}<ArrowRight size={17} /></Button>
            </div>
          ) : null}
        </section>
      </div>
    </main>
  );
}
