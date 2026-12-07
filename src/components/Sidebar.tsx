import { motion } from "motion/react";
import type { ReactNode } from "react";
import logo from "../../app-icon.png";
import { useLive } from "../lib/liveUsage";
import { type Route, useNavigation } from "../lib/navigation";
import styles from "./Sidebar.module.css";
import { StatusPill } from "./StatusPill";

const ITEMS: { route: Route; label: string; icon: ReactNode }[] = [
  {
    route: { name: "today" },
    label: "Today",
    icon: (
      <path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6 7 7M17 17l1.4 1.4M5.6 18.4 7 17M17 7l1.4-1.4M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z" />
    ),
  },
  {
    route: { name: "week" },
    label: "Week",
    icon: <path d="M5 20V10M10 20V4M15 20v-8M20 20V7" />,
  },
  {
    route: { name: "apps" },
    label: "Apps",
    icon: <path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z" />,
  },
  {
    route: { name: "limits" },
    label: "Limits",
    icon: <path d="M6 2h12M6 22h12M17 2v4a5 5 0 0 1-10 0V2M7 22v-4a5 5 0 0 1 10 0v4" />,
  },
];

export function Sidebar() {
  const { route, navigate } = useNavigation();
  const status = useLive((s) => s.status);
  // An app detail page belongs to the Apps section.
  const section = route.name === "app" ? "apps" : route.name;

  return (
    <nav className={styles.sidebar}>
      <div className={styles.brand}>
        <img src={logo} alt="" width={36} height={36} />
        <span>ScreenGlance</span>
      </div>
      <ul className={styles.items}>
        {ITEMS.map((item) => {
          const active = item.route.name === section;
          return (
            <li key={item.route.name}>
              <button
                className={styles.item}
                data-active={active}
                aria-current={active ? "page" : undefined}
                onClick={() => navigate(item.route)}
              >
                {active && <motion.span layoutId="nav-highlight" className={styles.highlight} />}
                <svg
                  className={styles.icon}
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="2"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  aria-hidden
                >
                  {item.icon}
                </svg>
                <span className={styles.label}>{item.label}</span>
              </button>
            </li>
          );
        })}
      </ul>
      <div className={styles.footer}>{status && <StatusPill status={status} />}</div>
    </nav>
  );
}
