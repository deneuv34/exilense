// @vitest-environment jsdom
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { DEMO_SAMPLES } from "../../src/domain/demoSamples";
import { App } from "../../src/main/App";
import { OverlayApp } from "../../src/overlay/OverlayApp";
import {
  resetMockIpcState,
  setMockGameDataAvailable,
  showOverlaySummary
} from "../../src/shared/ipc";

describe("ExiLense UI workflows (EX-08, QA-05, QA-07, QA-08, QA-17)", () => {
  beforeEach(() => {
    resetMockIpcState();
  });

  it("does not analyze on focus, defaults to PoE 2 1.0.1 EN, and clears raw paste buffer after manual Analyze", async () => {
    const user = userEvent.setup();
    render(<App />);

    await screen.findByRole("heading", { name: "ExiLense" });
    expect(screen.getByText("BETA 1.0.1-BETA.1")).toBeInTheDocument();
    expect(screen.getByLabelText("Game patch")).toHaveValue("poe2-1.0.1-en");

    const textarea = screen.getByLabelText("Waystone text input") as HTMLTextAreaElement;
    await user.click(textarea);
    expect(screen.getByText(/Select or load a profile/i)).toBeInTheDocument();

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

  it("scores real PoE 2 1.0.1 EN Waystones, renders extended rule labels, and routes poe2-next-unverified to REVIEW", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("tab", { name: /Profiles/i }));
    await user.click(screen.getByRole("button", { name: "Try Demo Profile" }));
    await user.click(screen.getByRole("tab", { name: "Analyze" }));

    const realWaystone = [
      "Item Class: Waystones",
      "Rarity: Magic",
      "Waystone (Tier 7) of Overpowering",
      "--------",
      "Monster Level: 71",
      "--------",
      "Monster have 92% increased Elemental Ailment Application",
      "--------",
      "Can be used in a Map Device, allowing you to enter a Map. Waystones can only be used once."
    ].join("\n");

    const input = screen.getByLabelText("Waystone text input");
    await user.click(input);
    await user.paste(realWaystone);
    await user.click(screen.getByRole("button", { name: "Analyze" }));

    let region = await screen.findByRole("region", { name: "Analysis result" });
    expect(within(region).getByText(/CAUTION/)).toBeInTheDocument();
    expect(within(region).getByText("25 / 100")).toBeInTheDocument();
    expect(within(region).getByText("Waystone Tier 7")).toBeInTheDocument();
    expect(within(region).getByText("1 of 1 modifier line recognized")).toBeInTheDocument();
    expect(
      within(region).getByText("Increased monster Elemental Ailment Application")
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /DEMO: HIGH/i }));
    region = await screen.findByRole("region", { name: "Analysis result" });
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

    await user.selectOptions(screen.getByLabelText("Game patch"), "poe2-next-unverified");
    expect(screen.getByText("UNVERIFIED PATCH")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /DEMO: HIGH/i }));
    region = await screen.findByRole("region", { name: "Analysis result" });
    expect(within(region).getByText(/REVIEW/)).toBeInTheDocument();
    expect(within(region).getByText("NO SCORE")).toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText("Game patch"), "0.1-demo");
    expect(screen.getByText("UNVERIFIED 0.1-DEMO")).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "About" }));
    expect(screen.getByText("Rule pack: 0.1-demo")).toBeInTheDocument();
    expect(screen.getByText("Status: unverified_demo")).toBeInTheDocument();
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
    const region = await screen.findByRole("region", { name: "Analysis result" });
    expect(within(region).getByText(/AVOID/)).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: /Profiles/i }));
    await user.click(screen.getByRole("button", { name: "Try Demo Profile" }));
    await user.click(screen.getByRole("tab", { name: "Analyze" }));
    expect(screen.getByText(/Select or load a profile/i)).toBeInTheDocument();
  });

  it("renders passive overlay summary with top 2 reasons, item name, and corner alignment", async () => {
    render(<OverlayApp />);
    const sample = {
      requestId: "ov-1",
      profileName: "Duelist Bleed",
      tier: 15,
      itemName: "Blood Conduit",
      verdict: "HIGH" as const,
      score: 60,
      topReasons: ["W2: Extra Chaos (+30)", "W3: Less Recovery (+20)"],
      moreReasonsCount: 1,
      coverageLabel: "2 of 2 modifier lines recognized",
      isDemo: true,
      isUnverifiedPack: true,
      durationSec: 8 as const
    };

    await act(async () => {
      await showOverlaySummary(sample, "top-right");
    });

    const topRoot = await screen.findByRole("status");
    expect(topRoot).toHaveClass("overlay-root", "corner-top");
    expect(topRoot).not.toHaveClass("corner-bottom");
    expect(screen.getByText(/HIGH/)).toBeInTheDocument();
    expect(screen.getByText("60 / 100")).toBeInTheDocument();
    expect(screen.getByText("Tier 15")).toBeInTheDocument();
    expect(screen.getByText("Blood Conduit")).toBeInTheDocument();
    expect(screen.getByText("W2: Extra Chaos (+30)")).toBeInTheDocument();
    expect(screen.getByText("W3: Less Recovery (+20)")).toBeInTheDocument();
    expect(screen.getByText("+1 more")).toBeInTheDocument();
    expect(screen.getByText("DEMO")).toBeInTheDocument();
    expect(screen.getByText("UNVERIFIED")).toBeInTheDocument();

    await act(async () => {
      await showOverlaySummary({ ...sample, requestId: "ov-2" }, "bottom-right");
    });

    const bottomRoot = screen.getByRole("status");
    expect(bottomRoot).toHaveClass("overlay-root", "corner-bottom");
    expect(bottomRoot).not.toHaveClass("corner-top");
    expect(screen.getByText("Blood Conduit")).toBeInTheDocument();
    expect(screen.getByText("Tier 15")).toBeInTheDocument();
    expect(screen.getByText("W2: Extra Chaos (+30)")).toBeInTheDocument();
    expect(screen.getByText("DEMO")).toBeInTheDocument();
    expect(screen.getByText("UNVERIFIED")).toBeInTheDocument();
  });

  it("renders Game Data & Patches tab across changelogs, history, waystone mods, and catalog", async () => {
    const user = userEvent.setup();
    render(<App />);

    expect(await screen.findByText("Data: PoE 2 1.0.1.2.2")).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Game Data & Patches" }));

    const summaryRegion = await screen.findByRole("region", { name: "Local game data summary" });
    expect(within(summaryRegion).getByText("PoE 2 1.0.1.2.2")).toBeInTheDocument();
    expect(within(summaryRegion).getByText("Commit a81cb43")).toBeInTheDocument();

    const detailRegion = await screen.findByRole("region", { name: "Patch changelog detail" });
    expect(within(detailRegion).getByText("Path of Exile 2 Patch 1.0.1")).toBeInTheDocument();
    expect(
      within(detailRegion).getByText("Adjusted Waystone (Tier 15) modifier weighting.")
    ).toBeInTheDocument();
    expect(
      within(detailRegion).getByText("Unique: UniqueAstramentis")
    ).toBeInTheDocument();
    expect(detailRegion.querySelector("a[href]")).toBeNull();

    await user.click(screen.getByRole("button", { name: /Patch 1\.0\.0c/i }));
    expect(
      await within(detailRegion).findByText("Fixed Shadow Illusion detonation timing.")
    ).toBeInTheDocument();
    expect(within(detailRegion).getByText("2 revisions")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Historical Changes" }));
    const historyRegion = await screen.findByRole("region", { name: "Historical entity changes" });
    expect(await within(historyRegion).findByText("Shadow Illusion")).toBeInTheDocument();
    expect(within(historyRegion).getByText("Compulsive Glare")).toBeInTheDocument();

    await user.selectOptions(within(historyRegion).getByLabelText("History change type"), "added");
    expect(await within(historyRegion).findByText("Compulsive Glare")).toBeInTheDocument();
    expect(within(historyRegion).queryByText("Shadow Illusion")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Waystone Mods" }));
    const modsRegion = await screen.findByRole("region", { name: "Waystone modifiers database" });
    expect(await within(modsRegion).findByText("of Chaos")).toBeInTheDocument();
    await user.type(within(modsRegion).getByLabelText("Search waystone mods"), "Overpowering");
    expect(await within(modsRegion).findByText("of Overpowering")).toBeInTheDocument();
    expect(within(modsRegion).queryByText("of Chaos")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Items & Catalog" }));
    const catalogRegion = await screen.findByRole("region", { name: "Game items and catalog" });
    await user.selectOptions(within(catalogRegion).getByLabelText("Catalog entity type"), "unique");
    expect(await within(catalogRegion).findByText("Astramentis")).toBeInTheDocument();
    expect(within(catalogRegion).queryByText("Waystone (Tier 15)")).not.toBeInTheDocument();

    setMockGameDataAvailable(false);
    await user.click(screen.getByRole("button", { name: "Reload Local DB" }));
    expect(await screen.findByText("DB Unavailable")).toBeInTheDocument();
    expect(screen.getByText("bun run gamedata:sync")).toBeInTheDocument();
  });
});
