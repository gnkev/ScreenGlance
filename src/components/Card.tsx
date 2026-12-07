import type { ReactNode } from "react";
import styles from "./Card.module.css";

interface Props {
  title?: ReactNode;
  /** Shown on the right of the title row. */
  aside?: ReactNode;
  /** A drag handle, at the far right of the title row (Settings). */
  handle?: ReactNode;
  className?: string;
  children: ReactNode;
}

export function Card({ title, aside, handle, className, children }: Props) {
  return (
    <section className={className ? `${styles.card} ${className}` : styles.card}>
      {(title || aside || handle) && (
        <header className={styles.header}>
          {title && <h2 className={styles.title}>{title}</h2>}
          {(aside || handle) && (
            <div className={styles.end}>
              {aside && <div className={styles.aside}>{aside}</div>}
              {handle}
            </div>
          )}
        </header>
      )}
      {children}
    </section>
  );
}
