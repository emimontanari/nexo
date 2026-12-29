import { test, expect } from "@playwright/test";

// Requires a hydrated site with the demo data, as profile-unsaved.spec.ts;
// NEXO_URL points it to another address.
const BASE = process.env.NEXO_URL ?? "http://127.0.0.1:3050";

// Both ways into the wizard: its own address, and the menu of the page.
for (const opened of ["URL", "menu"]) {
  test(`Escape in the wizard asks before losing data (${opened})`, async ({
    page,
  }) => {
    await page.goto(`${BASE}/acceso`);
    await page.waitForLoadState("networkidle");
    await page.fill("input[name=email]", "hr@nexo.dev");
    await page.fill("input[name=password]", "nexo-demo123");
    await page.keyboard.press("Enter");
    await page.waitForURL("**/panel");

    const wizard = page.locator("[data-usuarios=alta]");
    const question = page.getByText("¿Salir sin crear el usuario?");
    const suffix = opened === "URL" ? "?alta=usuario" : "";
    await page.goto(`${BASE}/admin/usuarios${suffix}`);
    await page.waitForLoadState("networkidle");
    const open = async () => {
      await page.locator("#usuarios-nuevo-trigger").click();
      await page.getByRole("menuitem", { name: /^Crear usuario/ }).click();
    };
    if (opened === "menu") await open();

    // A second Escape closes only the question, and the data stays.
    const first = wizard.locator("input:visible").first();
    await first.fill("z");
    for (let i = 0; i < 2; i++) {
      await page.keyboard.press("Escape");
      await expect(question).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(question).toHaveCount(0);
      await expect(first).toHaveValue("z");
    }
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Salir sin crear" }).click();
    await expect(wizard).toHaveCount(0);

    // Without data it just closes.
    await open();
    await expect(first).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(wizard).toHaveCount(0);
  });
}
