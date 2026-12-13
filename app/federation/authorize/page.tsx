import type { Metadata } from "next";
import { FederationAuthorize } from "../../components/federation-authorize";

export const metadata: Metadata = {
  title: "Join with your Hoffle account",
  robots: { index: false, follow: false },
};

/** Another Hoffle asks "is this really you?"; see docs/federation.md. */
export default function FederationAuthorizePage() {
  return <FederationAuthorize />;
}
