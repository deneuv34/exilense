import type { Verdict } from "../domain/types";

export function formatNumber(value: number): string {
  return value.toLocaleString("en-US");
}

export function formatDecimal(value: number): string {
  if (!Number.isFinite(value)) {
    return "∞";
  }
  const rounded = Math.round(value * 10) / 10;
  return Number.isInteger(rounded) ? `${rounded}` : rounded.toFixed(1);
}

export function formatSignedPercent(value: number): string {
  if (!Number.isFinite(value)) {
    return "+∞%";
  }
  const rounded = Math.round(value * 10) / 10;
  const formatted = Number.isInteger(rounded) ? `${rounded}` : rounded.toFixed(1);
  return rounded > 0 ? `+${formatted}%` : `${formatted}%`;
}

export function verdictSymbol(verdict: Verdict): string {
  switch (verdict) {
    case "HIGH":
      return "[!]";
    case "AVOID":
      return "[X]";
    case "CAUTION":
      return "[~]";
    case "LOW":
      return "[OK]";
    case "REVIEW":
      return "[?]";
    case "ERROR":
      return "[ERR]";
  }
}

export function formatTimestamp(iso?: string): string {
  if (!iso) {
    return "Not saved yet";
  }
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return iso;
  }
  return date.toLocaleString("en-US", {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit"
  });
}
