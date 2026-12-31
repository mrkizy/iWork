use iwork_domain::ade::{Action::*, Status::*, Wait, transition};
use proptest::prelude::*;
proptest! {
    #[test]
    fn lifecycle_rejects_unlisted_transitions_and_always_explains_blocking(
        states in prop::collection::vec((0usize..9,0usize..11),1..200)
    ) {
        let table=[vec![0,1,9],vec![1,2,3,4,9],vec![5,9],vec![1,6,7,8,9],vec![5,8,9],vec![5],vec![10],vec![],vec![]];
        for (s,a) in states {
            let before=[Queued,Active,Blocked,Validating,ReviewReady,Failed,Cancelling,Cancelled,Completed][s];
            let action=[Start,WaitReply,WaitChildren,Submit,Fail,Wake,Rework,Ready,Complete,Cancel,Stopped][a];
            let next=transition(before,action);
            prop_assert_eq!(next.is_some(),table[s].contains(&a));
            if let Some((after,why))=next {
                prop_assert_eq!(after==Blocked,why.is_some());
                prop_assert_eq!(why==Some(Wait::Children),action==WaitChildren);
                prop_assert_eq!(after==Cancelled,before==Cancelling);
            }
        }
    }
}
