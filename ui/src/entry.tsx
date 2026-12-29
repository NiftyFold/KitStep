import { createRoot } from "react-dom/client";
import { App } from "./main";
import "./style.css";
import "./cleaner.css";
import "./ai.css";

createRoot(document.getElementById("root")!).render(<App />);
