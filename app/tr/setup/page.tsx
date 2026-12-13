import type { Metadata } from "next";
import { SITE } from "../../components/site-chrome";
import { SetupPage, setupMetadata } from "../../components/setup-page";

export const metadata: Metadata = setupMetadata("tr", SITE);

export default function SetupTurkishRoute() {
  return <SetupPage lang="tr" />;
}
