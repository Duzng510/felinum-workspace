import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { ModalProvider } from "./components/Overlays";
import { StoreProvider } from "./state/store";
import "./styles/theme.css";
import "./styles/app.css";

const host = document.getElementById("root");
if (host === null) {
  throw new Error("index.html is missing #root");
}

createRoot(host).render(
  <StrictMode>
    <StoreProvider>
      <ModalProvider>
        <App />
      </ModalProvider>
    </StoreProvider>
  </StrictMode>,
);
