"use client";

import "../setup-assistant.css";
import { SetupAssistant } from "./setup-assistant";
import { SignedIn } from "./signed-in";

export function FinishSetup() {
  return (
    <SignedIn>
      <main className="sa-page">
        <SetupAssistant />
      </main>
    </SignedIn>
  );
}
