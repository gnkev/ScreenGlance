import { AnimatePresence, motion } from "motion/react";
import { useState } from "react";
import { Card } from "../components/Card";
import { LimitBar } from "../components/LimitBar";
import { LimitEditor } from "../components/LimitEditor";
import { LimitIcon } from "../components/LimitIcon";
import { formatDuration } from "../lib/format";
import {
  EVERY_DAY,
  appliesOn,
  daysText,
  limitName,
  limitSec,
  remainingText,
  selectUsed,
  useLimits,
} from "../lib/limits";
import { useLive } from "../lib/liveUsage";
import { stagger } from "../lib/motion";
import type { LimitInfo } from "../types/api";
import limits from "./LimitsScreen.module.css";
import styles from "./Screen.module.css";

export function LimitsScreen() {
  const list = useLimits();
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<number | null>(null);

  return (
    <div className={styles.stack}>
      <header className={styles.header}>
        <div>
          <h1 className={styles.title}>Limits</h1>
          <p className={styles.subtitle}>
            Daily time budgets: a heads-up at 90%, a friendly popup when time’s up
          </p>
        </div>
        {!adding && (
          <button
            className={styles.pillButton}
            onClick={() => {
              setAdding(true);
              setEditing(null);
            }}
          >
            + Add limit
          </button>
        )}
      </header>

      <AnimatePresence initial={false}>
        {adding && (
          <motion.div
            key="new"
            initial={{ opacity: 0, y: -8 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -8 }}
          >
            <Card title="New limit">
              <div className={limits.newForm}>
                <LimitEditor onDone={() => setAdding(false)} onCancel={() => setAdding(false)} />
              </div>
            </Card>
          </motion.div>
        )}
      </AnimatePresence>

      {list === null ? (
        <p className={styles.muted}>Loading…</p>
      ) : list.length === 0 ? (
        !adding && (
          <Card>
            <p className={limits.empty}>
              No limits yet. Give an app, a category like Games, or your whole PC a daily budget,
              and the bar fills as you go.
            </p>
          </Card>
        )
      ) : (
        <Card>
          <ul className={limits.list}>
            {list.map((limit, i) => (
              <motion.li
                key={limit.id}
                layout="position"
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0, transition: { delay: stagger(i) } }}
              >
                <LimitRow
                  limit={limit}
                  open={editing === limit.id}
                  onToggle={() => {
                    setEditing(editing === limit.id ? null : limit.id);
                    setAdding(false);
                  }}
                />
              </motion.li>
            ))}
          </ul>
        </Card>
      )}
    </div>
  );
}

function LimitRow({
  limit,
  open,
  onToggle,
}: {
  limit: LimitInfo;
  open: boolean;
  onToggle: () => void;
}) {
  const used = useLive(selectUsed(limit));
  const today = useLive((s) => s.day);
  const total = limitSec(limit);
  const active = appliesOn(limit, today);

  return (
    <div className={limits.item} data-off={!active}>
      <button type="button" className={limits.row} onClick={onToggle} aria-expanded={open}>
        <LimitIcon limit={limit} size={44} />
        <span className={limits.main}>
          <span className={limits.name}>
            <strong>{limitName(limit)}</strong>
            {limit.mode === "strict" && <span className={limits.tag}>Strict</span>}
            {limit.daysMask !== EVERY_DAY && (
              <span className={limits.tag}>{daysText(limit.daysMask)}</span>
            )}
            {!limit.enabled && <span className={limits.tag}>Off</span>}
          </span>
          <LimitBar usedSec={active ? used : 0} limitSec={total} size="large" />
        </span>
        <span className={limits.numbers}>
          <span className={limits.value}>
            {formatDuration(used)} <small>of {formatDuration(total)}</small>
          </span>
          <span className={limits.detail}>
            {!limit.enabled ? "Turned off" : !active ? "Not today" : remainingText(used, total)}
            {limit.extraMinutes > 0 && ` · +${limit.extraMinutes}m today`}
          </span>
        </span>
      </button>
      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            className={limits.editor}
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
          >
            <div className={limits.editorInner}>
              <LimitEditor limit={limit} onDone={onToggle} onCancel={onToggle} />
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
