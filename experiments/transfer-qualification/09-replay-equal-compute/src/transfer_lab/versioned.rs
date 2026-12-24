// Study-only boundary, not a production policy registry or artifact loader.
use serde::Serialize;
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize)]
pub(super) enum Schema { V1Clipped, V2Overflow }
impl Schema {
    pub(super) fn budget(self, value:Option<u32>, reference:Option<u32>)->Option<f32>{
        let value=value?;
        let reference=reference?;
        if reference==0{return None}
        Some(match self {
            Self::V1Clipped=>value.min(reference) as f32/reference as f32,
            Self::V2Overflow=>{
                let x=f64::from(value);
                (x/(x+f64::from(reference))) as f32
            }
        })
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_old_collision_breaks_without_unbounded_values(){
        for value in [53,70]{
            assert_eq!(Schema::V1Clipped.budget(Some(value),Some(48)),Some(1.));
        }
        let a=Schema::V2Overflow.budget(Some(53),Some(48)).unwrap();
        let b=Schema::V2Overflow.budget(Some(70),Some(48)).unwrap();
        assert!(0.5<a&&a<b&&b<1.);
        for budget in [16,48]{
            let mut last=-1.;
            for value in 0..=1024{
                let x=Schema::V2Overflow.budget(Some(value),Some(budget)).unwrap();
                assert!((0.0..=1.0).contains(&x)&&x>last);
                last=x;
            }
        }
        assert_eq!(Schema::V2Overflow.budget(None,Some(48)),None);
        assert_eq!(Schema::V2Overflow.budget(Some(2),None),None);
        assert_eq!(Schema::V2Overflow.budget(Some(2),Some(0)),None);
    }
}
