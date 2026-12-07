import { AnimatePresence, motion } from "motion/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import styles from "./App.module.css";
import { Sidebar } from "./components/Sidebar";
import { api, events } from "./lib/api";
import { reloadLimits, startLimits } from "./lib/limits";
import { startLiveUsage, useLive } from "./lib/liveUsage";
import { NavigationContext, type Route, routeFromSection, routeKey } from "./lib/navigation";
import { useSettings } from "./lib/settings";
import { Onboarding } from "./onboarding/Onboarding";
import { AppDetailScreen } from "./screens/AppDetailScreen";
import { AppsScreen } from "./screens/AppsScreen";
import { LimitsScreen } from "./screens/LimitsScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { TodayScreen } from "./screens/TodayScreen";
import { WeekScreen } from "./screens/WeekScreen";

export default function App() {
  const [history, setHistory] = useState<Route[]>([{ name: "today" }]);
  const route = history[history.length - 1];
  const error = useLive((s) => s.error);
  const day = useLive((s) => s.day);
  const mainRef = useRef<HTMLElement>(null);

  useEffect(() => startLiveUsage(), []);
  useEffect(() => startLimits(), []);
  // Time added to limits is per day: re-read them when the day changes.
  useEffect(() => {
    if (day) void reloadLimits();
  }, [day]);

  const navigate = useCallback((next: Route) => {
    // Sidebar destinations start a fresh history; an app detail stacks on top.
    setHistory((h) => (next.name === "app" ? [...h, next] : [next]));
  }, []);

  // Opened for a section (e.g. Settings from the tray or the widget): once
  // on load, and whenever asked while open.
  useEffect(() => {
    const go = (section: string | null) => {
      const next = section ? routeFromSection(section) : null;
      if (next) navigate(next);
    };
    api.takeDashboardSection().then(go, () => {});
    const subscription = events.onDashboardNavigate(go);
    return () => void subscription.then((unlisten) => unlisten());
  }, [navigate]);

  const settings = useSettings();
  const back = useCallback(() => setHistory((h) => (h.length > 1 ? h.slice(0, -1) : h)), []);
  const navigation = useMemo(() => ({ route, navigate, back }), [route, navigate, back]);

  return (
    <NavigationContext.Provider value={navigation}>
      <div className={styles.layout}>
        <Sidebar />
        <main className={styles.main} ref={mainRef}>
          {error && <p className={styles.error}>Couldn’t reach the tracker: {error}</p>}
          {/* Each screen starts at the top, once the old one has faded out. */}
          <AnimatePresence
            mode="wait"
            initial={false}
            onExitComplete={() => mainRef.current?.scrollTo({ top: 0 })}
          >
            <motion.div
              key={routeKey(route)}
              className={styles.screen}
              initial={{ opacity: 0, y: 12 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -8, transition: { duration: 0.12 } }}
            >
              {route.name === "today" && <TodayScreen />}
              {route.name === "week" && <WeekScreen />}
              {route.name === "apps" && <AppsScreen />}
              {route.name === "limits" && <LimitsScreen />}
              {route.name === "settings" && <SettingsScreen />}
              {route.name === "app" && <AppDetailScreen appId={route.appId} />}
            </motion.div>
          </AnimatePresence>
        </main>
      </div>
      {settings && !settings.onboarded && <Onboarding settings={settings} />}
    </NavigationContext.Provider>
  );
}
