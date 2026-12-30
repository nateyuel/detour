import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { connect, createDay, TooMany, type Socket } from "./connection";

function setup() {
  const sockets: (Socket & { sent: string[] })[] = [];
  const handlers = { onDay: vi.fn(), onRefused: vi.fn(), onStatus: vi.fn() };
  const connection = connect("ws://x", handlers, () => {
    const socket = {
      sent: [] as string[],
      onopen: null,
      onmessage: null,
      onclose: null,
      send: (data: string) => socket.sent.push(data),
      close: () => (socket as Socket).onclose?.(),
    };
    sockets.push(socket);
    return socket;
  });
  const last = () => sockets[sockets.length - 1];
  return { sockets, handlers, connection, last };
}

describe("a screen's connection", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("passes on days and refusals", () => {
    const { handlers, last } = setup();
    last().onopen?.();

    last().onmessage?.({ data: JSON.stringify({ type: "state", version: 3 }) });
    last().onmessage?.({ data: JSON.stringify({ type: "refused", reason: "No." }) });

    expect(handlers.onDay).toHaveBeenCalledWith({ type: "state", version: 3 });
    expect(handlers.onRefused).toHaveBeenCalledWith("No.");
  });

  it("does not queue a change made while disconnected", () => {
    const { connection, last } = setup();

    expect(connection.send({ type: "undo" })).toBe(false);
    last().onopen?.();
    expect(connection.send({ type: "undo" })).toBe(true);
    last().onclose?.();
    expect(connection.send({ type: "undo" })).toBe(false);

    expect(last().sent).toEqual(['{"type":"undo"}']);
  });

  it("comes back after a drop, waiting longer each time it fails", () => {
    const { sockets, handlers, last } = setup();

    last().onclose?.();
    expect(handlers.onStatus).toHaveBeenLastCalledWith("lost");
    vi.advanceTimersByTime(500);
    expect(sockets).toHaveLength(2);

    last().onclose?.();
    vi.advanceTimersByTime(999);
    expect(sockets).toHaveLength(2);
    vi.advanceTimersByTime(1);
    expect(sockets).toHaveLength(3);

    last().onopen?.();
    last().onclose?.();
    vi.advanceTimersByTime(500);
    expect(sockets).toHaveLength(4);
  });

  it("stays away once closed", () => {
    const { sockets, connection, last } = setup();
    last().onopen?.();

    connection.close();
    vi.advanceTimersByTime(60_000);

    expect(sockets).toHaveLength(1);
  });

  it("gives up on a day that is gone", () => {
    const { sockets, handlers, last } = setup();
    last().onopen?.();

    last().onmessage?.({ data: JSON.stringify({ type: "gone" }) });
    vi.advanceTimersByTime(60_000);

    expect(handlers.onStatus).toHaveBeenLastCalledWith("gone");
    expect(sockets).toHaveLength(1);
  });

  it("notices a connection that went quiet without closing", () => {
    const { sockets, handlers, last } = setup();
    last().onopen?.();
    const old = last();

    for (let i = 0; i < 10; i++) {
      vi.advanceTimersByTime(10_000);
      last().onmessage?.({ data: JSON.stringify({ type: "here" }) });
    }
    expect(handlers.onStatus).toHaveBeenLastCalledWith("live");
    vi.advanceTimersByTime(25_000);

    expect(handlers.onStatus).toHaveBeenLastCalledWith("lost");
    expect(old.onmessage).toBeNull();
    vi.advanceTimersByTime(500);
    expect(sockets).toHaveLength(2);
  });

  it("comes back at once when the network does", () => {
    const { sockets, connection, last } = setup();
    last().onopen?.();

    window.dispatchEvent(new Event("offline"));
    expect(connection.send({ type: "undo" })).toBe(false);
    window.dispatchEvent(new Event("online"));

    expect(sockets).toHaveLength(2);
    vi.advanceTimersByTime(20_000);
    expect(sockets).toHaveLength(2);
    connection.close();
  });
});

it("tells a visitor's limit from a server that is down", async () => {
  vi.stubGlobal("fetch", async () => new Response(null, { status: 429 }));
  await expect(createDay("http://x")).rejects.toBeInstanceOf(TooMany);

  vi.stubGlobal("fetch", async () => new Response(null, { status: 503 }));
  await expect(createDay("http://x")).rejects.not.toBeInstanceOf(TooMany);
});
