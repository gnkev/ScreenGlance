import dark from "../../app-icon.png";
import light from "../../app-icon-light.png";

/**
 * The app's logo: the dark tile in dark mode, a light one in light mode.
 * The theme setting reaches the page as `prefers-color-scheme`, so the
 * browser picks the right picture and switches it when the theme changes.
 */
export function Logo({ size }: { size: number }) {
  return (
    // display: contents lets the img sit in its parent's layout as before.
    <picture style={{ display: "contents" }}>
      <source srcSet={light} media="(prefers-color-scheme: light)" />
      <img src={dark} alt="" width={size} height={size} />
    </picture>
  );
}
