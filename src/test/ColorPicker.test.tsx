import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

afterEach(cleanup);
import { ColorSwatches } from "../components/ColorSwatches";
import { contrastWithWhite, hexToHsv, hsvToHex, normalizeHex } from "../lib/color";

const open = () => fireEvent.click(screen.getByLabelText("Pick any colour"));

describe("colour maths", () => {
  it("normalises hex", () => {
    expect(normalizeHex("abc")).toBe("#AABBCC");
    expect(normalizeHex("#12ab34")).toBe("#12AB34");
    expect(normalizeHex("#12")).toBeNull();
  });
  it("round-trips hex through HSV", () => {
    for (const c of ["#4B4FD8", "#0F6E62", "#FFFFFF", "#000000", "#FBF0B8"]) expect(hsvToHex(hexToHsv(c))).toBe(c);
  });
  it("rates white text on a colour", () => {
    expect(contrastWithWhite("#000000")).toBeGreaterThan(20);
    expect(contrastWithWhite("#FBF0B8")).toBeLessThan(2);
  });
});

describe("colour popover", () => {
  const props = { name: "c", colors: ["#4B4FD8"], value: "#4B4FD8" };
  it("opens, and Cancel leaves the colour alone", () => {
    const onChange = vi.fn();
    render(<ColorSwatches {...props} onChange={onChange} />);
    open();
    expect(screen.getByRole("dialog", { name: "Pick a colour" })).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Hex"), { target: { value: "#FF0000" } });
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(onChange).not.toHaveBeenCalled();
  });
  it("closes with Escape without reaching the dialog behind", () => {
    const outer = vi.fn();
    render(
      <div onKeyDown={outer}>
        <ColorSwatches {...props} onChange={() => {}} />
      </div>,
    );
    open();
    fireEvent.keyDown(screen.getByRole("slider", { name: "Saturation and brightness" }), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(outer).not.toHaveBeenCalled();
  });
  it("syncs RGB with hex and moves the square with the keyboard", () => {
    const onChange = vi.fn();
    render(<ColorSwatches {...props} onChange={onChange} />);
    open();
    fireEvent.change(screen.getByLabelText("Hex"), { target: { value: "#FF0000" } });
    expect((screen.getByLabelText("R") as HTMLInputElement).value).toBe("255");
    fireEvent.keyDown(screen.getByRole("slider", { name: "Saturation and brightness" }), { key: "ArrowLeft", shiftKey: true });
    fireEvent.click(screen.getByRole("button", { name: "Use colour" }));
    expect(onChange).toHaveBeenCalledWith("#FF1919");
  });
  it("warns when white text is too faint", () => {
    render(<ColorSwatches {...props} onChange={() => {}} contrast />);
    open();
    fireEvent.change(screen.getByLabelText("Hex"), { target: { value: "#FFF3B0" } });
    expect(screen.getByText(/too faint/)).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Hex"), { target: { value: "#0F6E62" } });
    expect(screen.getByText(/readable/)).toBeTruthy();
  });
  it("has no + for a fixed palette", () => {
    render(<ColorSwatches {...props} custom={false} onChange={() => {}} />);
    expect(screen.queryByLabelText("Pick any colour")).toBeNull();
  });
});
