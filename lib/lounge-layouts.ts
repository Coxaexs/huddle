/**
 * Which home a server's Living Room is: the classic one-room lounge, or a whole
 * apartment with a kitchen, bedrooms and a bathroom. Chosen per server in
 * Server settings, so everyone in a call walks round the same floor plan.
 */
export const LOUNGE_LAYOUTS = ["classic", "purple", "upperwest"] as const;
export type LoungeLayout = (typeof LOUNGE_LAYOUTS)[number];

export const LOUNGE_LAYOUT_INFO: Record<LoungeLayout, { label: string; description: string }> = {
  classic: {
    label: "Classic living room",
    description: "The cosy one-room lounge with the fireplace, the cushion circles and the window nook.",
  },
  purple: {
    label: "Purple apartment",
    description: "A 90s city flat: purple walls, a big open kitchen, mismatched dining chairs, two bedrooms, a bathroom and a balcony over the city.",
  },
  upperwest: {
    label: "Upper West Side apartment",
    description: "A 2000s uptown flat: brick-red living room, bay window seat, a kitchen behind a hatch, two bedrooms and a bathroom.",
  },
};

export const isLoungeLayout = (value: unknown): value is LoungeLayout =>
  typeof value === "string" && (LOUNGE_LAYOUTS as readonly string[]).includes(value);

export const normalizeLoungeLayout = (value: unknown): LoungeLayout => (isLoungeLayout(value) ? value : "classic");
