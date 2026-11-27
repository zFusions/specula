import { useEffect, useState } from "react";
import { LangProvider } from "./i18n";
import Overview from "./screens/Overview";
import Themes from "./screens/Themes";
import Feeds from "./screens/Feeds";
import Discord from "./screens/Discord";
import History from "./screens/History";
import Settings from "./screens/Settings";
import Profile from "./screens/Profile";
import { AmbientBackdrop } from "./components/AmbientBackdrop";
import { AppShell } from "./components/AppShell";
import Onboarding from "./screens/Onboarding";
import { Spinner } from "./components/ui/Spinner";
import { api } from "./lib/ipc";
import { ToastProvider } from "./lib/toast";
import type { Screen } from "./types";

function Shell() {
  const [view, setView] = useState<Screen>("overview");
  const [onboarded, setOnboarded] = useState<boolean | null>(null);
  const [editingProfile, setEditingProfile] = useState(false);

  useEffect(() => {
    Promise.all([api.listThemes(), api.listInterestAnswers()])
      .then(async ([themes, answers]) => {
        if (import.meta.env.DEV) {
          await api.saveInterestAnswers([]);
          await api.saveWatchPreferences({
            focus_types: [],
            keywords: [],
            excluded_keywords: [],
            volume: "balanced",
          });
          setOnboarded(false);
          return;
        }
        setOnboarded(themes.length > 0 && answers.length > 0);
      })
      .catch(() => setOnboarded(false));
  }, []);

  if (onboarded === null) {
    return (
      <div className="app app--boot app--plain">
        <AmbientBackdrop />
        <div className="boot">
          <Spinner />
        </div>
      </div>
    );
  }

  if (!onboarded || editingProfile) {
    return <Onboarding
      editing={onboarded && editingProfile}
      onCancel={onboarded && editingProfile ? () => setEditingProfile(false) : undefined}
      onComplete={() => {
        const wasEditing = onboarded;
        setOnboarded(true);
        setEditingProfile(false);
        if (!wasEditing) setView("overview");
      }}
    />;
  }

  return (
    <AppShell screen={view} onNav={setView}>
      {view === "overview" && <Overview />}
      {view === "themes" && <Themes onPersonalize={() => setEditingProfile(true)} />}
      {view === "feeds" && <Feeds />}
      {view === "discord" && <Discord />}
      {view === "history" && <History />}
      {view === "profile" && (
        <Profile onRedoProfile={async () => {
          await api.saveInterestAnswers([]);
          await api.saveWatchPreferences({
            focus_types: [],
            keywords: [],
            excluded_keywords: [],
            volume: "balanced",
          });
          setEditingProfile(true);
        }} />
      )}
      {view === "settings" && <Settings />}
    </AppShell>
  );
}

export default function App() {
  return (
    <LangProvider>
      <ToastProvider>
        <Shell />
      </ToastProvider>
    </LangProvider>
  );
}
