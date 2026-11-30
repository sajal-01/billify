import { createHashRouter, RouterProvider } from "react-router";
import { routes } from "@/app/router/routes";

const router = createHashRouter(routes);
export default function App() {
  return <RouterProvider router={router} />;
}
