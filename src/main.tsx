import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import MiniRecorder from "./components/MiniRecorder";
import "./index.css";

const isMini = window.location.hash === "#mini";
if (isMini) document.documentElement.classList.add("mini");

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>{isMini ? <MiniRecorder /> : <App />}</React.StrictMode>,
);
