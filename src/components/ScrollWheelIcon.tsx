export function ScrollWheelIcon({ direction, size = 16 }: { direction: "up" | "down"; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.8}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      className={`scroll-wheel-icon scroll-wheel-${direction}`}
    >
      <rect x="2.5" y="2.5" width="12" height="19" rx="6" />
      <path d="M8.5 6.5v4" />
      {direction === "up" ? (
        <path d="M20 17V7m-3 3 3-3 3 3" />
      ) : (
        <path d="M20 7v10m-3-3 3 3 3-3" />
      )}
    </svg>
  );
}
