import type { Metadata, Viewport } from "next";
import localFont from "next/font/local";

import "./globals.css";

// The width axis gives the narrow, road-sign cut used for times and names.
// Kept in the repository so a build never waits on a font server.
const archivo = localFont({
  src: "../fonts/archivo.woff2",
  variable: "--font-archivo",
  weight: "100 900",
  declarations: [{ prop: "font-stretch", value: "62% 125%" }],
});

export const metadata: Metadata = {
  title: "Detour",
  description: "Repairs a day of field visits when a van breaks down or a job runs late.",
};

export const viewport: Viewport = { width: "device-width", initialScale: 1 };

export default function RootLayout({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="en" className={`${archivo.variable} h-full antialiased`}>
      <body className="flex min-h-full flex-col bg-paper font-sans text-ink">{children}</body>
    </html>
  );
}
