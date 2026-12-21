export type MouseButtonIconName = "left" | "right" | "middle" | "forward" | "backward";

/**
 * A mouse silhouette with the actual physical control highlighted.
 * `pressed` is only used by macro steps/actions: filled means down,
 * outlined with an up arrow means released.
 */
export function MouseButtonIcon({
  button,
  size = 18,
  pressed,
  className,
}: {
  button: MouseButtonIconName;
  size?: number;
  pressed?: boolean;
  className?: string;
}) {
  const activeFill = pressed === false ? "none" : "currentColor";
  const activeOpacity = pressed === false ? 0.16 : 1;
  const sideOpacity = (active: boolean) => (active ? 1 : 0.38);
  const body = "M12 2.25C8.55 2.25 6.25 5.05 6.25 8.8V14.5C6.25 18.65 8.55 21.75 12 21.75C15.45 21.75 17.75 18.65 17.75 14.5V8.8C17.75 5.05 15.45 2.25 12 2.25Z";
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.55"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      data-mouse-button-icon={button}
      data-mouse-state={pressed === undefined ? "map" : pressed ? "down" : "up"}
    >
      <path d={body} />
      <path d="M6.3 11.1H17.7" />
      {button === "left" && <path d="M12 2.25C8.55 2.25 6.25 5.05 6.25 8.8V11.1H12Z" fill={activeFill} fillOpacity={activeOpacity} stroke="none" />}
      {button === "right" && <path d="M12 2.25C15.45 2.25 17.75 5.05 17.75 8.8V11.1H12Z" fill={activeFill} fillOpacity={activeOpacity} stroke="none" />}
      <rect
        x="10.45"
        y="4.3"
        width="3.1"
        height="6.1"
        rx="1.55"
        fill={button === "middle" ? activeFill : "none"}
        fillOpacity={button === "middle" ? activeOpacity : undefined}
        stroke="currentColor"
        strokeOpacity={button === "middle" ? 1 : 0.52}
        strokeWidth="1.35"
      />
      <rect
        x="2.75"
        y="10.9"
        width="3.55"
        height="3.6"
        rx="1.8"
        fill={button === "forward" ? activeFill : "none"}
        fillOpacity={button === "forward" ? activeOpacity : undefined}
        strokeOpacity={sideOpacity(button === "forward")}
        strokeWidth="1.35"
      />
      <rect
        x="2.75"
        y="15.1"
        width="3.55"
        height="3.6"
        rx="1.8"
        fill={button === "backward" ? activeFill : "none"}
        fillOpacity={button === "backward" ? activeOpacity : undefined}
        strokeOpacity={sideOpacity(button === "backward")}
        strokeWidth="1.35"
      />
      {pressed === true && <path d="M20.15 13.95L21.75 15.65L23.35 13.95M21.75 15.45V20.1" strokeWidth="1.55" />}
      {pressed === false && <path d="M20.15 18.05L21.75 16.35L23.35 18.05M21.75 16.55V11.9" strokeWidth="1.55" />}
    </svg>
  );
}
