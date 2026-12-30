import type { Metadata } from "next";

import { Evidence } from "@/evidence/Evidence";

import "@/evidence/evidence.css";

export const metadata: Metadata = {
  title: "Evidence for Detour",
  description: "How fast Detour repairs a day, how few customers it disturbs, and where it falls short.",
};

export default function Page() {
  return <Evidence />;
}
