import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { TablePagination } from "@/components/common/TablePagination";
import { Button } from "./button";
import { SearchInput } from "./search-input";
import { SortableTableHeading } from "./sortable-table-heading";
import { Switch } from "./switch";

it("keeps form semantics for search, switches, and pending actions", async () => {
  const user = userEvent.setup();
  const save = vi.fn();
  render(
    <>
      <label htmlFor="search">Find a customer</label>
      <SearchInput id="search" />
      <Switch aria-label="Include archived customers" />
      <Button disabled aria-busy="true" onClick={save}>
        Saving…
      </Button>
    </>,
  );

  const search = screen.getByRole("searchbox", { name: "Find a customer" });
  await user.type(search, "Patel");
  expect(search).toHaveValue("Patel");
  const toggle = screen.getByRole("switch", {
    name: "Include archived customers",
  });
  await user.tab();
  expect(toggle).toHaveFocus();
  await user.keyboard(" ");
  expect(toggle).toBeChecked();
  const button = screen.getByRole("button", { name: "Saving…", busy: true });
  expect(button).toBeDisabled();
  await user.click(button);
  expect(save).not.toHaveBeenCalled();
});

it("announces the current sort and keeps sort and pagination keyboard operable", async () => {
  const user = userEvent.setup();
  const sort = vi.fn();
  const page = vi.fn();
  const view = render(
    <>
      <table>
        <thead>
          <tr>
            <SortableTableHeading direction="desc" onSort={sort}>
              Date
            </SortableTableHeading>
          </tr>
        </thead>
      </table>
      <TablePagination
        total={23}
        offset={0}
        pageSize={10}
        onPageChange={page}
      />
    </>,
  );
  expect(screen.getByRole("columnheader", { name: "Date" })).toHaveAttribute(
    "aria-sort",
    "descending",
  );
  await user.tab();
  await user.keyboard("{Enter}");
  expect(sort).toHaveBeenCalledOnce();

  const nav = within(
    screen.getByRole("navigation", { name: "Table pagination" }),
  );
  expect(nav.getByText("Showing 1–10 of 23")).toBeInTheDocument();
  expect(nav.getByRole("button", { name: "Previous" })).toBeDisabled();
  await user.tab();
  await user.keyboard("{Enter}");
  expect(page).toHaveBeenCalledWith(10);

  view.rerender(
    <TablePagination total={0} offset={0} pageSize={10} onPageChange={page} />,
  );
  expect(screen.getByText("Showing 0 of 0")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Next" })).toBeDisabled();
});
