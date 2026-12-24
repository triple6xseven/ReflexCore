use std::{cmp::Reverse,collections::{BinaryHeap,HashMap}};
type Result<T> = std::result::Result<T,Box<dyn std::error::Error>>;
pub(crate) fn plan_edges(
    initial: &str,
    target: &str,
    skills: &[(&str, &str, &str, u32)],
) -> Result<Vec<usize>> {
    if initial == target {
        return Ok(Vec::new());
    }
    let mut best = HashMap::from([(initial, (0u64, 0usize))]);
    let mut predecessor: HashMap<&str, (&str, usize)> = HashMap::new();
    let mut queue = BinaryHeap::from([Reverse((0u64, 0usize, initial))]);

    let mut indexes: Vec<usize> = (0..skills.len()).collect();
    indexes.sort_by(|&left, &right| skills[left].0.cmp(skills[right].0));

    let mut outgoing: HashMap<&str, Vec<usize>> = HashMap::new();
    for index in indexes {
        outgoing.entry(skills[index].1).or_default().push(index);
    }
    while let Some(Reverse((cost, hops, state))) = queue.pop() {
        if best.get(state) != Some(&(cost, hops)) {
            continue;
        }
        if state == target {
            break;
        }
        let Some(edges) = outgoing.get(state) else {
            continue;
        };
        for &index in edges {
            let (_, _, to, edge_cost) = skills[index];
            let next_cost = cost + u64::from(edge_cost);
            let next_hops = hops + 1;
            let candidate = (next_cost, next_hops);
            if best.get(to).is_none_or(|old| candidate < *old) {
                best.insert(to, candidate);
                predecessor.insert(to, (state, index));
                queue.push(Reverse((next_cost, next_hops, to)));
            }
        }
    }
    if !best.contains_key(target) {
        return Err("No verified skill path reaches the requested goal".into());
    }
    let mut path = Vec::new();
    let mut cursor = target;
    while cursor != initial {
        let (previous, index) = predecessor
            .get(cursor)
            .ok_or("Planner predecessor chain is incomplete")?;
        path.push(*index);
        cursor = previous;
    }
    path.reverse();
    Ok(path)
}


fn brute(state:&str,target:&str,edges:&[(&str,&str,&str,u32)],visited:&mut Vec<String>)->Option<(u64,usize)>{
    if state==target{return Some((0,0))}
    let mut best=None;
    for (_,from,to,cost) in edges{
        if *from!=state || visited.iter().any(|x|x==to){continue}
        visited.push((*to).to_owned());
        if let Some((c,h))=brute(to,target,edges,visited){
            let next=(c+u64::from(*cost),h+1);
            if best.is_none_or(|old|next<old){best=Some(next)}
        }
        visited.pop();
    }
    best
}
fn evaluate(plan: &[usize], edges:&[(&str,&str,&str,u32)],from:&str,to:&str)->(u64,usize,Vec<String>){
    let mut cursor=from;let mut total=0;let mut ids=vec![];
    for &i in plan{
        let (id,source,next,cost)=edges[i];
        assert_eq!(cursor,source);cursor=next;
        total+=u64::from(cost);ids.push(id.to_owned());
    }
    assert_eq!(cursor,to);
    (total,plan.len(),ids)
}
fn main(){
    let nodes=["a","b","c","d","e"];
    let ids=(0..12).map(|i|format!("e{i:02}")).collect::<Vec<_>>();
    let mut state=0x1435_2026_1224u64;
    let mut random=||{state=state.wrapping_mul(6364136223846793005).wrapping_add(1);state>>32};
    let mut queries=0;let mut reachable=0;let mut unreachable=0;
    for _ in 0..700{
        let edge_count=(random()%13)as usize;
        let mut edges=Vec::new();
        for id in ids.iter().take(edge_count){
            let a=(random()%5)as usize;let b=(random()%5)as usize;
            if a==b{continue}
            // Include zero cost in pure planner contract. Valid Goals require
            // positive costs, so this is additionally a bounded stress case.
            edges.push((id.as_str(),nodes[a],nodes[b],(random()%6)as u32));
        }
        let mut reversed=edges.clone();reversed.reverse();
        for from in nodes{for to in nodes{
            let expected=brute(from,to,&edges,&mut vec![from.into()]);
            let a=plan_edges(from,to,&edges);
            let b=plan_edges(from,to,&reversed);
            if let Some(cost)=expected{
                let c=evaluate(&a.unwrap(),&edges,from,to);
                let d=evaluate(&b.unwrap(),&reversed,from,to);
                assert_eq!((c.0,c.1),cost);
                assert_eq!((d.0,d.1),cost);
                assert_eq!(c.2,d.2);
                reachable+=1;
            }else{
                assert!(a.is_err()&&b.is_err());unreachable+=1;
            }
            queries+=1;
        }}
    }
    println!("{queries} deterministic and cost/hop differential queries; reachable={reachable}; unreachable={unreachable}");
}
