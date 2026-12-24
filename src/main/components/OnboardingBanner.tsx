interface OnboardingBannerProps {
  onDismiss: () => void;
}

export function OnboardingBanner({ onDismiss }: OnboardingBannerProps) {
  return (
    <section className="banner" aria-label="Usage boundaries">
      <div className="stack" style={{ gap: 4, maxWidth: 820 }}>
        <strong>First-run notice: local processing only</strong>
        <span className="muted">
          ExiLense processes Waystone text locally and covers eight modifier families (W1-W8). It
          never monitors your clipboard, reads game memory or files, or sends inputs to Path of
          Exile 2. Paste mode is ready immediately. Optional hotkey mode starts OFF on every launch
          and requires separate session consent.
        </span>
        <span className="muted">
          Clipboard limitation: if Ctrl+C fails inside the game, your clipboard may still contain
          a previous item. Always verify the item title, tier, and modifiers before entering a map.
        </span>
      </div>
      <button type="button" className="btn btn-sm" onClick={onDismiss}>
        Dismiss notice
      </button>
    </section>
  );
}
