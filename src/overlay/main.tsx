import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { OverlayApp } from "./OverlayApp";
import "./overlay.css";

const container = document.getElementById("overlay-root");
if (container) {
  createRoot(container).render(
    <StrictMode>
      <OverlayApp />
    </StrictMode>
  );
}
