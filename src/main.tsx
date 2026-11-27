import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { mountWindowChrome } from "./mountWindowChrome";
import "./styles.css";

mountWindowChrome();

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
