import type { Metadata } from "next";
import { FinishSetup } from "../components/finish-setup";

export const metadata: Metadata = {
  title: "Finish setting up",
  robots: { index: false, follow: false },
};

/** Where a self-hosted Hoffle's owner lands right after claiming it. */
export default function FinishSetupPage() {
  return <FinishSetup />;
}
