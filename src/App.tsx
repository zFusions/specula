import { useEffect, useState } from "react";
import { LangProvider } from "./i18n";
import Overview from "./screens/Overview";
import Themes from "./screens/Themes";
import Feeds from "./screens/Feeds";
import Discord from "./screens/Discord";
import History from "./screens/History";
import Settings from "./screens/Settings";
import Onboarding from "./screens/Onboarding";
import Profile from "./screens/Profile";
import { AmbientBackdrop } from "./components/AmbientBackdrop";
import { AppShell } from "./components/AppShell";
import { Spinner } from "./components/ui/Spinner";
import { api } from "./lib/ipc";
import { ToastProvider } from "./lib/toast";
import { DevRibbon } from "./components/DevRibbon";
import type { Screen } from "./types";

function Shell() {
  const [view, setView] = useState<Screen>("overview");
  const [booting, setBooting] = useState(true);
  const [needsOnboarding, setNeedsOnboarding] = useState(false);
  const [editingProfile, setEditingProfile] = useState(false);

  useEffect(() => {
    api
      .listInterestAnswers()
      .then((answers) => setNeedsOnboarding(answers.length === 0))
      .catch(() => setNeedsOnboarding(false))
      .finally(() => setBooting(false));
  }, []);

  if (booting) {
    return (
      <div className="app app--boot app--plain">
        <AmbientBackdrop />
        <div className="boot">
          <Spinner />
        </div>
      </div>
    );
  }

  if (needsOnboarding) {
    return (
      <Onboarding
        onComplete={() => {
          setNeedsOnboarding(false);
          setView("overview");
        }}
      />
    );
  }

  if (editingProfile) {
    return (
      <Onboarding
        editing
        onCancel={() => setEditingProfile(false)}
        onComplete={() => {
          setEditingProfile(false);
          setView("profile");
        }}
      />
    );
  }

  return (
    <AppShell screen={view} onNav={setView}>
      {view === "overview" && <Overview />}
      {view === "themes" && <Themes />}
      {view === "feeds" && <Feeds />}
      {view === "discord" && <Discord />}
      {view === "history" && <History />}
      {view === "profile" && (
        <Profile
          onRedoProfile={async () => {
            setEditingProfile(true);
          }}
        />
      )}
      {view === "settings" && <Settings />}
    </AppShell>
  );
}

export default function App() {
  return (
    <LangProvider>
      <ToastProvider>
        <DevRibbon />
        <Shell />
      </ToastProvider>
    </LangProvider>
  );
}