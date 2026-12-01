import { test, expect } from "@playwright/test";

// Requires the dev server running on the configured site address
// (see README: `cargo leptos serve`, or the manual LEPTOS_SITE_ADDR launch).
test("landing renders the Nexo shell", async ({ page }) => {
  await page.goto("http://127.0.0.1:3050/");

  await expect(page).toHaveTitle("Nexo — Plataforma de RR.HH.");

  await expect(page.locator("h1")).toHaveText("Nexo");
});
