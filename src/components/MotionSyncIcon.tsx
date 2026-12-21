/**
 * Motion Sync — "Sync Orbit" (concept 05).
 *
 * Two counter-flowing orbit arcs lock around a central cadence node. Unlike
 * the Waves glyph used by Ripple Control, this silhouette is closed, vertical
 * and circular, while inheriting the surrounding icon color and stroke weight.
 */
export function MotionSyncIcon({ size = 15, className }: { size?: number; className?: string }) {
  return (
    <svg
      className={className}
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      data-motion-sync-icon="sync-orbit"
    >
      <path d="M4.2 9.3C5.3 5.9 8.3 3.8 12 3.8C15.7 3.8 18.9 5.9 20.1 9.2" />
      <path d="M16.9 9.3H20.3V5.9" />
      <path d="M19.8 14.7C18.7 18.1 15.7 20.2 12 20.2C8.3 20.2 5.1 18.1 3.9 14.8" />
      <path d="M7.1 14.7H3.7V18.1" />
      <path d="M12 8.1V15.9" />
      <circle cx="12" cy="12" r="1.8" fill="currentColor" stroke="none" />
    </svg>
  );
}
