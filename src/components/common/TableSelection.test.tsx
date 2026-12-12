// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "./TableSelection";

function Example({ rows, onOpen }: { rows: string[]; onOpen: () => void }) {
  const selection = useTableSelection(rows, (row) => row);
  return (
    <table>
      <thead>
        <tr>
          <TableSelectAll selection={selection} />
          <th>Name</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row} onClick={onOpen} onKeyDown={onOpen}>
            <TableSelectRow selection={selection} rowId={row} label={row} />
            <td>{row}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

it("selects and clears the current rows, including mixed state, without opening them", async () => {
  const user = userEvent.setup();
  const onOpen = vi.fn();
  const { rerender } = render(
    <Example rows={["Alpha", "Beta"]} onOpen={onOpen} />,
  );
  const all = screen.getByRole("checkbox", { name: "Select all rows" });
  const alpha = screen.getByRole("checkbox", { name: "Select Alpha" });
  const beta = screen.getByRole("checkbox", { name: "Select Beta" });

  await user.click(alpha);
  expect(all).toBePartiallyChecked();
  await user.click(all);
  expect(all).toBeChecked();
  expect(beta).toBeChecked();
  await user.click(all);
  expect(alpha).not.toBeChecked();
  expect(beta).not.toBeChecked();
  beta.focus();
  await user.keyboard(" ");
  expect(beta).toBeChecked();
  expect(onOpen).not.toHaveBeenCalled();

  rerender(<Example rows={["Alpha"]} onOpen={onOpen} />);
  expect(all).not.toBePartiallyChecked();
  expect(all).not.toBeChecked();
  rerender(<Example rows={[]} onOpen={onOpen} />);
  expect(all).toBeDisabled();
});
