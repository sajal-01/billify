// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { createHashRouter, RouterProvider } from "react-router";
import { routes } from "@/app/router/routes";

const router = createHashRouter(routes);
export default function App() {
  return <RouterProvider router={router} />;
}
