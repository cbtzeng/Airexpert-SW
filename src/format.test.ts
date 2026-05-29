import { describe, it, expect } from "vitest";
import { connLabel, fmt, fmtInt, fmtTime } from "./format";

describe("connLabel", () => {
  it("maps states to Chinese", () => {
    expect(connLabel("polling")).toBe("輪詢中");
    expect(connLabel("connecting")).toBe("連線中");
    expect(connLabel("reconnecting")).toBe("重連中");
    expect(connLabel("disconnected")).toBe("已停止");
    expect(connLabel(null)).toBe("未連線");
  });
});

describe("fmt", () => {
  it("formats numbers with digits", () => {
    expect(fmt(7.5, 2)).toBe("7.50");
    expect(fmt(55.5)).toBe("55.5");
  });
  it("shows dash for missing/NaN", () => {
    expect(fmt(null)).toBe("—");
    expect(fmt(undefined)).toBe("—");
    expect(fmt(NaN)).toBe("—");
  });
});

describe("fmtInt", () => {
  it("rounds and dashes", () => {
    expect(fmtInt(2950)).toBe("2950");
    expect(fmtInt(null)).toBe("—");
  });
});

describe("fmtTime", () => {
  it("dash for null/invalid", () => {
    expect(fmtTime(null)).toBe("—");
    expect(fmtTime("nope")).toBe("—");
  });
  it("formats a valid iso (not dash)", () => {
    expect(fmtTime("2026-05-29T12:00:00Z")).not.toBe("—");
  });
});
