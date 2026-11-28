import { createContext } from "react";
import type { PodQueue } from "../../../jennifer/report/podQueue";

/** 절이 만든 호출 줄 하나를 모든 도메인 카드가 나눠 쓴다. 없으면(카드만 그린 경우) 줄 없이 바로 부른다. */
export const PodQueueContext = createContext<PodQueue | null>(null);
