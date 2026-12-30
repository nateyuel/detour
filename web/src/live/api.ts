const API = process.env.NEXT_PUBLIC_API_URL || "http://localhost:8200";

/** The API's address in full: it may be set as a path, as behind a proxy. */
export const apiUrl = () =>
  new URL(API, window.location.href).toString().replace(/\/$/, "");
