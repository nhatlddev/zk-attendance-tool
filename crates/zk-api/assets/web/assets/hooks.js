import{u as e}from"./useQuery.js";import{ay as r}from"./index.js";const o=()=>r("/api/v1/stats/overview"),s={all:["overview"]};function i(){return e({queryKey:s.all,queryFn:o})}export{s as o,i as u};
