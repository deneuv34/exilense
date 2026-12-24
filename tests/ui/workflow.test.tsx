// @vitest-environment jsdom
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { DEMO_SAMPLES } from "../../src/domain/demoSamples";
import { App } from "../../src/main/App";
import { OverlayApp } from "../../src/overlay/OverlayApp";
import { resetMockIpcState, showOverlaySummary } from "../../src/shared/ipc";

describe("ExiLense UI workflows (EX-08, QA-05, QA-07, QA-08, QA-17)", () => {
  beforeEach(() => {
    resetMockIpcState();
  });

  it("does not analyze on focus and clears raw paste buffer after manual Analyze", async () => {
    const user = userEvent.setup();
    render(<App />);

    await screen.findByRole("heading", { name: "ExiLense" });
    const textarea = screen.getByLabelText("Waystone text input") as HTMLTextAreaElement;

    await user.click(textarea);
    expect(screen.getByText(/Select or load a profile/i)).toBeInTheDocument();

    // Load demo profile via Profiles tab first
    await user.click(screen.getByRole("tab", { name: /Profiles/i }));
    await user.click(screen.getByRole("button", { name: "Try Demo Profile" }));
    await user.click(screen.getByRole("tab", { name: "Analyze" }));

    const input = screen.getByLabelText("Waystone text input") as HTMLTextAreaElement;
    await user.click(input);
    await user.paste(DEMO_SAMPLES[0]!.text);
    expect(input.value.length).toBeGreaterThan(0);

    await user.click(screen.getByRole("button", { name: "Analyze" }));

    const resultRegion = await screen.findByRole("region", { name: "Analysis result" });
    expect(within(resultRegion).getByText(/HIGH/)).toBeInTheDocument();
    expect(within(resultRegion).getByText("60 / 100")).toBeInTheDocument();
    expect(input.value).toBe("");
  });

  it("renders DEMO badge across verdicts and routes unverified 1.0.1 patch to REVIEW", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: /DEMO: HIGH/i }));
    let region = await screen.findByRole("region", { name: "Analysis result" });
    expect(within(region).getByText("DEMO")).toBeInTheDocument();
    expect(within(region).getByText("60 / 100")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /DEMO: CAUTION/i }));
    region = await screen.findByRole("region", { name: "Analysis result" });
    expect(within(region).getByText(/CAUTION/)).toBeInTheDocument();
    expect(within(region).getByText("30 / 100")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /DEMO: REVIEW/i }));
    region = await screen.findByRole("region", { name: "Analysis result" });
    expect(within(region).getByText(/REVIEW/)).toBeInTheDocument();
    expect(within(region).getByText("NO SCORE")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /DEMO: LOW/i }));
    region = await screen.findByRole("region", { name: "Analysis result" });
    expect(within(region).getByText(/LOW/)).toBeInTheDocument();
    expect(within(region).getByText("0 / 100")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /DEMO: ERROR/i }));
    region = await screen.findByRole("alert", { name: "Analysis result" });
    expect(within(region).getByText(/ERROR/)).toBeInTheDocument();
    expect(within(region).getByText("NOT_WAYSTONE")).toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText("Game patch"), "poe2-1.0.1-en");
    await user.click(screen.getByRole("button", { name: /DEMO: HIGH/i }));
    region = await screen.findByRole("region", { name: "Analysis result" });
    expect(within(region).getByText(/REVIEW/)).toBeInTheDocument();
    expect(within(region).getByText("NO SCORE")).toBeInTheDocument();
  });

  it("creates a profile, displays QA-08 Defence Analyzer gaps, and clears stale results on switch", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("tab", { name: /Profiles/i }));
    await user.click(screen.getByRole("button", { name: "New Profile" }));

    const form = screen.getByRole("region", { name: "New profile form" });
    await user.type(within(form).getByLabelText(/Profile name/i), "Main Duelist");
    await user.type(within(form).getByLabelText(/Life \(required/i), "3500");
    await user.type(within(form).getByLabelText(/Energy Shield/i), "0");

    const totalInputs = within(form).getAllByLabelText("Total %");
    const capInputs = within(form).getAllByLabelText("Cap %");
    await user.type(totalInputs[0]!, "95");
    await user.type(capInputs[0]!, "75");
    await user.type(totalInputs[1]!, "62");
    await user.type(capInputs[1]!, "75");
    await user.type(totalInputs[2]!, "75");
    await user.type(capInputs[2]!, "75");
    await user.type(totalInputs[3]!, "-10");
    await user.type(capInputs[3]!, "75");

    await user.click(within(form).getByLabelText(/W8:/i));
    await user.click(within(form).getByRole("button", { name: "Create Profile" }));

    const rows = await screen.findAllByRole("row");
    const chaosRow = rows.find((r) => within(r).queryByText("Chaos"));
    const coldRow = rows.find((r) => within(r).queryByText("Cold"));
    const fireRow = rows.find((r) => within(r).queryByText("Fire"));
    expect(chaosRow).toHaveTextContent("-85 pts");
    expect(coldRow).toHaveTextContent("-13 pts");
    expect(fireRow).toHaveTextContent("+20 pts");

    await user.click(screen.getByRole("tab", { name: "Analyze" }));
    await user.click(screen.getByRole("button", { name: /DEMO: AVOID Trigger/i }));
    let region = await screen.findByRole("region", { name: "Analysis result" });
    expect(within(region).getByText(/AVOID/)).toBeInTheDocument();

    // Switching profile clears previous result
    await user.click(screen.getByRole("tab", { name: /Profiles/i }));
    await user.click(screen.getByRole("button", { name: "Try Demo Profile" }));
    await user.click(screen.getByRole("tab", { name: "Analyze" }));
    expect(screen.getByText(/Select or load a profile/i)).toBeInTheDocument();
  });

  it("renders passive overlay summary with top 2 reasons and remainder count", async () => {
    render(<OverlayApp />);
    await act(async () => {
      await showOverlaySummary(
        {
          requestId: "ov-1",
          profileName: "Duelist Bleed",
          tier: 15,
          itemName: "Blood Conduit",
          verdict: "HIGH",
          score: 60,
          topReasons: ["W2: Extra Chaos (+30)", "W3: Less Recovery (+20)"],
          moreReasonsCount: 1,
          coverageLabel: "2 of 2 modifier lines recognized",
          isDemo: true,
          isUnverifiedPack: true,
          durationSec: 8
        },
        "top-right"
      );
    });

    expect(await screen.findByText(/HIGH/)).toBeInTheDocument();
    expect(screen.getByText("60 / 100")).toBeInTheDocument();
    expect(screen.getByText("Tier 15")).toBeInTheDocument();
    expect(screen.getByText("+1 more")).toBeInTheDocument();
    expect(screen.getByText("DEMO")).toBeInTheDocument();
    expect(screen.getByText("UNVERIFIED")).toBeInTheDocument();
  });
});
