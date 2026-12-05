import type { Metadata } from "next";
import { SITE } from "../components/site-chrome";
import { SetupPage, setupMetadata } from "../components/setup-page";

export const metadata: Metadata = setupMetadata("en", SITE);

export default function SetupRoute() {
  return <SetupPage lang="en" />;
}
