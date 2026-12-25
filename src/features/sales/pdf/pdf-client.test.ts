// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { expect, it, vi } from "vitest";
import { renderDocDefinitionToBytes } from "./pdf-client";

it("retries a failed local font load and shares initialization across exports", async () => {
  const fetchFont = vi
    .spyOn(globalThis, "fetch")
    .mockResolvedValueOnce(new Response(null, { status: 404 }));
  const render = () =>
    renderDocDefinitionToBytes({
      defaultStyle: { font: "NotoSans" },
      content: [
        { text: "Invoice ₹10" },
        { text: "रसीद", font: "NotoSansDevanagari", bold: true },
        {
          image:
            "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABAQMAAAAl21bKAAAABlBMVEUAAAD///+l2Z/dAAAACklEQVR4nGNgAAAAAgABSK+kcQAAAABJRU5ErkJggg==",
        },
      ],
    });
  try {
    expect(fetchFont).not.toHaveBeenCalled();
    await expect(render()).rejects.toThrow(/bundled PDF font .*404/);
    expect(fetchFont).toHaveBeenCalledTimes(5);
    const exports = await Promise.all([render(), render()]);
    for (const bytes of exports) {
      expect(new TextDecoder().decode(bytes.slice(0, 5))).toBe("%PDF-");
    }
    await render();
    expect(fetchFont).toHaveBeenCalledTimes(10);
  } finally {
    fetchFont.mockRestore();
  }
});

it.each([
  ["https://example.invalid/private.png", /access to URL denied/i],
  ["private-file.png", /access to local file denied/i],
])("rejects non-bundled image resources: %s", async (image, error) => {
  await expect(
    renderDocDefinitionToBytes({
      defaultStyle: { font: "NotoSans" },
      images: { external: image },
      content: [{ image: "external" }],
    }),
  ).rejects.toThrow(error);
});
