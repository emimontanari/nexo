import { test, expect } from "@playwright/test";

// Requires a hydrated site with the demo data (see README: `cargo leptos
// serve`); NEXO_URL points it to another address.
const BASE = process.env.NEXO_URL ?? "http://127.0.0.1:3050";

// Every way out of the card being edited, after ONE change of ONE control.
for (const way of ["Escape", "Volver", "Trabajo"]) {
  test(`one change in the profile asks before leaving (${way})`, async ({
    page,
  }) => {
    await page.goto(`${BASE}/acceso`);
    await page.waitForLoadState("networkidle");
    await page.fill("input[name=email]", "hr@nexo.dev");
    await page.fill("input[name=password]", "nexo-demo123");
    await page.keyboard.press("Enter");
    await page.waitForURL("**/panel");

    await page.goto(`${BASE}/admin/usuarios`);
    const id = await page
      .locator("[data-row-key]")
      .first()
      .getAttribute("data-row-key");
    await page.goto(
      `${BASE}/admin/usuarios?perfil=${id}&seccion=general&editar=basica`,
    );
    await page.waitForLoadState("networkidle");
    await page.locator('[name="input[first_name]"]').fill("Cambiado");

    if (way === "Escape") {
      await page.keyboard.press("Escape");
    } else if (way === "Volver") {
      await page.getByRole("link", { name: "Volver a Usuarios" }).click();
    } else {
      await page
        .getByRole("navigation", { name: "Secciones del perfil" })
        .getByRole("link", { name: way })
        .click();
    }

    await expect(page.locator("#perfil-salir")).toBeVisible();
    await expect(page.locator('[name="input[first_name]"]')).toHaveValue(
      "Cambiado",
    );
  });
}
