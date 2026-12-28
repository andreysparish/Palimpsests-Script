import React from "react";
import ReactDOM from "react-dom/client";

import App from "./App";
import { backend } from "./backend";
import "./styles.css";

const root = document.getElementById("root");
if (!root) {
  // A blank window with nothing said is the hardest state to make anything of.
  throw new Error("mount point #root not found in index.html");
}

ReactDOM.createRoot(root).render(
  <React.StrictMode>
    <App backend={backend} />
  </React.StrictMode>,
);
