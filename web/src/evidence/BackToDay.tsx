"use client";

/** Back to the day it was opened from, which is kept in that page's address. */
export function BackToDay() {
  return (
    // eslint-disable-next-line @next/next/no-html-link-for-pages
    <a
      href="/"
      onClick={(event) => {
        const plain = !(event.metaKey || event.ctrlKey || event.shiftKey);
        if (!plain || !document.referrer.startsWith(`${window.location.origin}/?`)) return;
        event.preventDefault();
        window.location.assign(document.referrer);
      }}
    >
      Detour
    </a>
  );
}
